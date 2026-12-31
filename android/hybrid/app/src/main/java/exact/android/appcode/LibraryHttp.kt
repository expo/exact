package exact.android

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import android.os.ext.SdkExtensions
import java.io.BufferedInputStream
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.io.InputStream
import java.io.RandomAccessFile
import java.net.HttpURLConnection
import java.net.InetSocketAddress
import java.net.Proxy
import java.net.ProxySelector
import java.net.Socket
import java.net.URI
import java.net.URL
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.charset.StandardCharsets
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.ConcurrentLinkedQueue
import java.util.concurrent.Executors
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.ScheduledExecutorService
import java.util.concurrent.ScheduledFuture
import java.util.concurrent.Semaphore
import java.util.concurrent.SynchronousQueue
import java.util.concurrent.ThreadPoolExecutor
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicReference
import javax.net.ssl.SNIHostName
import javax.net.ssl.SSLSocket
import javax.net.ssl.SSLSocketFactory

internal const val LIBRARY_HTTP = true

internal const val LIBRARY_HTTP_DEFAULT_IDLE_MS = 60_000L

internal const val LIB_HTTP_EV_HEAD = 1
internal const val LIB_HTTP_EV_CHUNK = 2
internal const val LIB_HTTP_EV_BODY_WANT = 3
internal const val LIB_HTTP_EV_FILE_DONE = 4
internal const val LIB_HTTP_EV_FAILED = 5

internal const val LIB_HTTP_BODY_NONE = 0
internal const val LIB_HTTP_BODY_BYTES = 1
internal const val LIB_HTTP_BODY_STREAM = 2
internal const val LIB_HTTP_BODY_FILE = 3

internal const val LIB_HTTP_DEST_STREAM = 0
internal const val LIB_HTTP_DEST_FILE = 1

// HTTP/1.1 has one request on a connection at a time. Opening more than about 100 at once slows a
// first burst.
private const val CONNECTIONS_PER_HOST = 100

internal object LibraryHttpNative {
    @JvmStatic
    external fun install(handle: Long, factory: LibraryHttpFactory)

    @JvmStatic
    external fun onEvent(
        poolCtx: Long,
        id: Long,
        kind: Int,
        status: Int,
        data: ByteArray?,
        extra: Long,
    )

    @JvmStatic
    external fun release(poolCtx: Long)

    @JvmStatic
    external fun transferUpdate(mgrCtx: Long, payload: ByteArray)

    @JvmStatic
    external fun releaseTransfers(mgrCtx: Long)
}

internal fun installLibraryHttp(handle: Long, context: Context) {
    val app = context.applicationContext
    LibraryHttpNative.install(handle, object : LibraryHttpFactory(app) {
        override fun open(poolCtx: Long) = if (ROOT_SETTINGS) {
            SettledPool(super.open(poolCtx)) { app.flushSettings() }
        } else {
            super.open(poolCtx)
        }
    })
}

internal typealias LibraryHttpEvent =
    (poolCtx: Long, id: Long, kind: Int, status: Int, data: ByteArray?, extra: Long) -> Unit

internal typealias LibraryHttpRelease = (poolCtx: Long) -> Unit

/** One pooled asynchronous streaming HTTP client belonging to one opened app library (LLP 1279, P12). */
internal interface LibraryHttpPool {
    fun start(
        id: Long,
        head: ByteBuffer,
        bodyKind: Int,
        body: ByteBuffer,
        bodyOffset: Long,
        bodyLength: Long,
        destKind: Int,
        destPath: ByteBuffer,
        timeoutKind: Int,
        timeoutMs: Long,
        writes: Boolean,
    )

    fun readNext(id: Long)

    fun pushBody(id: Long, data: ByteBuffer, eof: Boolean)

    fun cancel(id: Long)

    fun close()
}

/** Starts each write to a server after [first]. */
internal class SettledPool(
    private val pool: LibraryHttpPool,
    private val first: () -> Unit,
) : LibraryHttpPool by pool {
    override fun start(
        id: Long,
        head: ByteBuffer,
        bodyKind: Int,
        body: ByteBuffer,
        bodyOffset: Long,
        bodyLength: Long,
        destKind: Int,
        destPath: ByteBuffer,
        timeoutKind: Int,
        timeoutMs: Long,
        writes: Boolean,
    ) {
        if (writes) first()
        pool.start(
            id,
            head,
            bodyKind,
            body,
            bodyOffset,
            bodyLength,
            destKind,
            destPath,
            timeoutKind,
            timeoutMs,
            writes,
        )
    }
}

internal open class LibraryHttpFactory(
    private val appContext: Context,
    private val onEvent: LibraryHttpEvent = LibraryHttpNative::onEvent,
    private val onRelease: LibraryHttpRelease = LibraryHttpNative::release,
) {
    open fun open(poolCtx: Long): LibraryHttpPool {
        val hasHttpEngine = Build.VERSION.SDK_INT >= 34 ||
            (Build.VERSION.SDK_INT >= 31 && SdkExtensions.getExtensionVersion(Build.VERSION_CODES.S) >= 7)
        val hasNetworkStatePerm = appContext.checkSelfPermission(
            Manifest.permission.ACCESS_NETWORK_STATE,
        ) == PackageManager.PERMISSION_GRANTED
        if (hasHttpEngine && hasNetworkStatePerm) {
            try {
                return AndroidLibraryHttpPool(appContext, poolCtx, onEvent, onRelease)
            } catch (_: Throwable) {
            }
        }
        return UrlConnectionLibraryHttpPool(poolCtx, onEvent, onRelease)
    }

    open fun openTransfers(mgrCtx: Long): LibraryTransferManager {
        val dir = File(appContext.filesDir, "exact-transfers")
        return LibraryTransferManager(dir, appContext, mgrCtx)
    }

    open fun dataDir(): String = appContext.filesDir.absolutePath

    open fun cachesDir(): String = appContext.cacheDir.absolutePath
}

internal fun originKeyOf(urlText: String): String = runCatching {
    val u = URL(urlText)
    val port = if (u.port > 0) u.port else u.defaultPort
    "${u.protocol.lowercase()}://${u.host.lowercase()}:$port"
}.getOrDefault(urlText)

internal data class DecodedLibraryHead(
    val url: String,
    val method: String,
    val headers: List<Pair<String, String>>,
)

internal fun decodeLibraryHead(buf: ByteBuffer): DecodedLibraryHead? {
    val slice = buf.duplicate().order(ByteOrder.LITTLE_ENDIAN)
    fun readInt(): Int? = if (slice.remaining() >= 4) slice.int else null
    fun readStr(): String? {
        val len = readInt() ?: return null
        if (len < 0 || len > slice.remaining()) return null
        val bytes = ByteArray(len)
        slice.get(bytes)
        return String(bytes, StandardCharsets.UTF_8)
    }
    val url = readStr() ?: return null
    val method = readStr() ?: return null
    val count = readInt() ?: return null
    if (count < 0) return null
    val headers = ArrayList<Pair<String, String>>(count)
    for (i in 0 until count) {
        val name = readStr() ?: return null
        val value = readStr() ?: return null
        headers.add(name to value)
    }
    return if (slice.remaining() == 0) DecodedLibraryHead(url, method, headers) else null
}

internal fun copyByteBuffer(buf: ByteBuffer): ByteArray {
    val slice = buf.duplicate()
    val len = slice.remaining()
    if (len <= 0) return ByteArray(0)
    val bytes = ByteArray(len)
    slice.get(bytes)
    return bytes
}

internal fun encodeLibraryHeaders(headers: List<Pair<String, String>>): ByteArray {
    if (headers.isEmpty()) return ByteArray(0)
    val pairs = ArrayList<Pair<ByteArray, ByteArray>>(headers.size)
    var total = 4
    for ((k, v) in headers) {
        val kb = k.toByteArray(StandardCharsets.UTF_8)
        val vb = v.toByteArray(StandardCharsets.UTF_8)
        pairs.add(kb to vb)
        total += 8 + kb.size + vb.size
    }
    val buf = ByteBuffer.allocate(total).order(ByteOrder.LITTLE_ENDIAN)
    buf.putInt(pairs.size)
    for ((kb, vb) in pairs) {
        buf.putInt(kb.size)
        buf.put(kb)
        buf.putInt(vb.size)
        buf.put(vb)
    }
    return buf.array()
}

internal fun encodeLibraryHeaderEntries(headers: List<Map.Entry<String, String>>): ByteArray {
    if (headers.isEmpty()) return ByteArray(0)
    val count = headers.size
    val keys = arrayOfNulls<ByteArray>(count)
    val vals = arrayOfNulls<ByteArray>(count)
    var total = 4
    for (i in 0 until count) {
        val entry = headers[i]
        val kb = entry.key.toByteArray(StandardCharsets.UTF_8)
        val vb = entry.value.toByteArray(StandardCharsets.UTF_8)
        keys[i] = kb
        vals[i] = vb
        total += 8 + kb.size + vb.size
    }
    val buf = ByteBuffer.allocate(total).order(ByteOrder.LITTLE_ENDIAN)
    buf.putInt(count)
    for (i in 0 until count) {
        val kb = keys[i]!!
        val vb = vals[i]!!
        buf.putInt(kb.size)
        buf.put(kb)
        buf.putInt(vb.size)
        buf.put(vb)
    }
    return buf.array()
}

/**
 * Hybrid Android pool pairing `PlatformLibraryHttpEngine` (HTTP/2 & HTTP/3 multiplexing + full
 * duplex) with a lazy 100-connection-per-host `UrlConnectionLibraryHttpPool` for HTTP/1.1 origins:
 * - Plain `http://` always routes to the 100-connection pool (Cronet caps H1 at 6 connections).
 * - `https://` starts on `HttpEngine`; if a burst arrives while an HTTPS origin's protocol is
 *   unknown, a single zero-HTTP-byte TLS ALPN probe classifies it in ~15 ms so HTTP/1.1-only
 *   HTTPS servers also use up to 100 connections while HTTP/2 & HTTP/3 stay multiplexed on
 *   `HttpEngine`. Streaming request bodies stay on `HttpEngine` for full-duplex support.
 */
internal class AndroidLibraryHttpPool(
    appContext: Context,
    private val poolCtx: Long,
    private val onEvent: LibraryHttpEvent,
    private val onRelease: LibraryHttpRelease,
    private val idleTimeoutMs: Long = LIBRARY_HTTP_DEFAULT_IDLE_MS,
) : LibraryHttpPool {
    companion object {
        private const val PROTO_H1 = 1
        private const val PROTO_H2 = 2
    }

    private class QueuedStart(
        val id: Long,
        val head: ByteArray,
        val bodyKind: Int,
        val body: ByteArray,
        val bodyOffset: Long,
        val bodyLength: Long,
        val destKind: Int,
        val destPath: ByteArray,
        val timeoutKind: Int,
        val timeoutMs: Long,
        val writes: Boolean,
    )

    private val closed = AtomicBoolean(false)
    private val childRefs = AtomicInteger(1)
    private val routes = ConcurrentHashMap<Long, Boolean>()
    private val originProtocols = ConcurrentHashMap<String, Int>()
    private val pendingLock = Any()
    private val probingOrigins = HashSet<String>()
    private val queuedByOrigin = HashMap<String, ArrayList<QueuedStart>>()
    private val queuedIdToOrigin = HashMap<Long, String>()

    private val enginePool = PlatformLibraryHttpEngine(
        appContext = appContext,
        poolCtx = poolCtx,
        onEvent = ::dispatchEvent,
        onRelease = { releaseChild() },
        onProtocol = ::observeProtocol,
        idleTimeoutMs = idleTimeoutMs,
    )

    private val urlPoolLock = Any()
    @Volatile private var urlPool: UrlConnectionLibraryHttpPool? = null

    private fun getOrOpenUrlPool(): UrlConnectionLibraryHttpPool? {
        urlPool?.let { return it }
        synchronized(urlPoolLock) {
            if (closed.get()) return null
            urlPool?.let { return it }
            childRefs.incrementAndGet()
            val created = UrlConnectionLibraryHttpPool(
                poolCtx = poolCtx,
                onEvent = ::dispatchEvent,
                onRelease = { releaseChild() },
                idleTimeoutMs = idleTimeoutMs,
            )
            urlPool = created
            return created
        }
    }

    private fun releaseChild() {
        if (childRefs.decrementAndGet() == 0) {
            onRelease(poolCtx)
        }
    }

    private fun dispatchEvent(
        ctx: Long,
        id: Long,
        kind: Int,
        status: Int,
        data: ByteArray?,
        extra: Long,
    ) {
        if (kind == LIB_HTTP_EV_FAILED || kind == LIB_HTTP_EV_FILE_DONE ||
            (kind == LIB_HTTP_EV_CHUNK && extra != 0L)
        ) {
            routes.remove(id)
        }
        onEvent(ctx, id, kind, status, data, extra)
    }

    private fun observeProtocol(origin: String, protocol: String) {
        val lower = protocol.lowercase()
        val classified = when {
            lower.startsWith("h2") || lower.startsWith("h3") || lower.contains("quic") -> PROTO_H2
            lower.startsWith("http/1") -> PROTO_H1
            else -> return
        }
        setOriginProtocol(origin, classified)
    }

    private fun setOriginProtocol(origin: String, proto: Int) {
        originProtocols[origin] = proto
        val flushed = synchronized(pendingLock) {
            probingOrigins.remove(origin)
            val list = queuedByOrigin.remove(origin) ?: return
            for (q in list) queuedIdToOrigin.remove(q.id)
            list
        }
        if (closed.get()) return
        for (q in flushed) {
            val useUrl = proto == PROTO_H1 && q.bodyKind != LIB_HTTP_BODY_STREAM
            dispatchNow(
                useUrl,
                q.id,
                ByteBuffer.wrap(q.head),
                q.bodyKind,
                ByteBuffer.wrap(q.body),
                q.bodyOffset,
                q.bodyLength,
                q.destKind,
                ByteBuffer.wrap(q.destPath),
                q.timeoutKind,
                q.timeoutMs,
                q.writes,
            )
        }
    }

    private fun startAlpnProbe(origin: String, urlText: String) {
        val t = Thread({
            var result = PROTO_H2
            try {
                val u = URL(urlText)
                val uri = URI(urlText)
                val proxies = runCatching { ProxySelector.getDefault()?.select(uri) }.getOrNull()
                val directOnly = proxies.isNullOrEmpty() || proxies.all { it.type() == Proxy.Type.DIRECT }
                if (directOnly) {
                    val port = if (u.port > 0) u.port else 443
                    val raw = Socket()
                    raw.use { s ->
                        s.connect(InetSocketAddress(u.host, port), 2000)
                        s.soTimeout = 2000
                        val ssl = (SSLSocketFactory.getDefault() as SSLSocketFactory)
                            .createSocket(s, u.host, port, true) as SSLSocket
                        ssl.use { tls ->
                            val params = tls.sslParameters
                            params.endpointIdentificationAlgorithm = "HTTPS"
                            if (!u.host.contains(':') && !u.host.all { it.isDigit() || it == '.' }) {
                                params.serverNames = listOf(SNIHostName(u.host))
                            }
                            if (Build.VERSION.SDK_INT >= 29) {
                                params.applicationProtocols = arrayOf("h2", "http/1.1")
                            }
                            tls.sslParameters = params
                            tls.startHandshake()
                            val negotiated = if (Build.VERSION.SDK_INT >= 29) {
                                runCatching { tls.applicationProtocol }.getOrNull().orEmpty()
                            } else {
                                ""
                            }
                            result = if (negotiated.equals("h2", ignoreCase = true)) PROTO_H2 else PROTO_H1
                        }
                    }
                }
            } catch (_: Throwable) {
                // On probe error (e.g. proxy or custom trust), stay on HttpEngine safely.
                result = PROTO_H2
            }
            setOriginProtocol(origin, result)
        }, "ExactAlpnProbe")
        t.isDaemon = true
        t.start()
    }

    private fun dispatchNow(
        useUrlPool: Boolean,
        id: Long,
        head: ByteBuffer,
        bodyKind: Int,
        body: ByteBuffer,
        bodyOffset: Long,
        bodyLength: Long,
        destKind: Int,
        destPath: ByteBuffer,
        timeoutKind: Int,
        timeoutMs: Long,
        writes: Boolean,
    ) {
        if (useUrlPool) {
            val pool = getOrOpenUrlPool() ?: return
            routes[id] = true
            pool.start(
                id, head, bodyKind, body, bodyOffset, bodyLength,
                destKind, destPath, timeoutKind, timeoutMs, writes,
            )
        } else {
            routes[id] = false
            enginePool.start(
                id, head, bodyKind, body, bodyOffset, bodyLength,
                destKind, destPath, timeoutKind, timeoutMs, writes,
            )
        }
    }

    override fun start(
        id: Long,
        head: ByteBuffer,
        bodyKind: Int,
        body: ByteBuffer,
        bodyOffset: Long,
        bodyLength: Long,
        destKind: Int,
        destPath: ByteBuffer,
        timeoutKind: Int,
        timeoutMs: Long,
        writes: Boolean,
    ) {
        if (closed.get()) return
        val parsed = decodeLibraryHead(head)
        if (parsed == null) {
            dispatchNow(
                false, id, head, bodyKind, body, bodyOffset, bodyLength,
                destKind, destPath, timeoutKind, timeoutMs, writes,
            )
            return
        }
        // Full-duplex streaming uploads stay on HttpEngine.
        if (bodyKind == LIB_HTTP_BODY_STREAM) {
            dispatchNow(
                false, id, head, bodyKind, body, bodyOffset, bodyLength,
                destKind, destPath, timeoutKind, timeoutMs, writes,
            )
            return
        }
        if (parsed.url.startsWith("http://", ignoreCase = true)) {
            dispatchNow(
                true, id, head, bodyKind, body, bodyOffset, bodyLength,
                destKind, destPath, timeoutKind, timeoutMs, writes,
            )
            return
        }
        val origin = originKeyOf(parsed.url)
        when (originProtocols[origin]) {
            PROTO_H1 -> {
                dispatchNow(
                    true, id, head, bodyKind, body, bodyOffset, bodyLength,
                    destKind, destPath, timeoutKind, timeoutMs, writes,
                )
                return
            }
            PROTO_H2 -> {
                dispatchNow(
                    false, id, head, bodyKind, body, bodyOffset, bodyLength,
                    destKind, destPath, timeoutKind, timeoutMs, writes,
                )
                return
            }
        }
        // Unknown HTTPS origin: first request starts immediately on HttpEngine (0 ms added to
        // single-request latency) while triggering one zero-byte TLS ALPN probe; concurrent burst
        // peers wait ~15 ms for the probe so H1-only bursts fan out across 100 connections.
        var launchProbe = false
        var queued = false
        synchronized(pendingLock) {
            val known = originProtocols[origin]
            if (known != null) {
                // Resolved concurrently before we took the lock.
            } else if (!probingOrigins.contains(origin)) {
                probingOrigins.add(origin)
                launchProbe = true
            } else {
                val list = queuedByOrigin.getOrPut(origin) { ArrayList() }
                list.add(
                    QueuedStart(
                        id,
                        copyByteBuffer(head),
                        bodyKind,
                        copyByteBuffer(body),
                        bodyOffset,
                        bodyLength,
                        destKind,
                        copyByteBuffer(destPath),
                        timeoutKind,
                        timeoutMs,
                        writes,
                    ),
                )
                queuedIdToOrigin[id] = origin
                queued = true
            }
        }
        if (launchProbe) {
            startAlpnProbe(origin, parsed.url)
        }
        if (!queued) {
            val useUrl = originProtocols[origin] == PROTO_H1
            dispatchNow(
                useUrl, id, head, bodyKind, body, bodyOffset, bodyLength,
                destKind, destPath, timeoutKind, timeoutMs, writes,
            )
        }
    }

    override fun readNext(id: Long) {
        when (routes[id]) {
            true -> urlPool?.readNext(id)
            false -> enginePool.readNext(id)
            null -> {}
        }
    }

    override fun pushBody(id: Long, data: ByteBuffer, eof: Boolean) {
        when (routes[id]) {
            true -> urlPool?.pushBody(id, data, eof)
            false -> enginePool.pushBody(id, data, eof)
            null -> {}
        }
    }

    override fun cancel(id: Long) {
        val removedQueued = synchronized(pendingLock) {
            val origin = queuedIdToOrigin.remove(id)
            if (origin != null) {
                queuedByOrigin[origin]?.removeAll { it.id == id }
                true
            } else {
                false
            }
        }
        if (removedQueued) return
        when (routes.remove(id)) {
            true -> urlPool?.cancel(id)
            false -> enginePool.cancel(id)
            null -> {
                enginePool.cancel(id)
                urlPool?.cancel(id)
            }
        }
    }

    override fun close() {
        if (!closed.compareAndSet(false, true)) return
        synchronized(pendingLock) {
            queuedByOrigin.clear()
            queuedIdToOrigin.clear()
            probingOrigins.clear()
        }
        routes.clear()
        enginePool.close()
        val u = synchronized(urlPoolLock) { urlPool }
        u?.close()
    }
}

/**
 * Pooled streaming HTTP/1.1 client (up to 100 concurrent connections per host) used for plain
 * `http://`, HTTP/1.1-only HTTPS servers, API 29-30 devices, and JVM unit tests.
 * Redirects are never followed; writes stream with fixed/chunked length (or a fresh socket for
 * empty writes) so `HttpURLConnection` never retries a write on a closed keep-alive connection.
 */
internal class UrlConnectionLibraryHttpPool(
    private val poolCtx: Long,
    private val onEvent: LibraryHttpEvent,
    private val onRelease: LibraryHttpRelease,
    private val idleTimeoutMs: Long = LIBRARY_HTTP_DEFAULT_IDLE_MS,
) : LibraryHttpPool {
    private class BodyChunk(val data: ByteArray, val eof: Boolean)

    private class ActiveCall(val id: Long) {
        val cancelled = AtomicBoolean(false)
        val timedOut = AtomicBoolean(false)
        val readCredits = Semaphore(1)
        val bodyQueue = LinkedBlockingQueue<BodyChunk>()
        val conn = AtomicReference<HttpURLConnection?>(null)
        val socket = AtomicReference<Socket?>(null)
        val thread = AtomicReference<Thread?>(null)
        val timer = AtomicReference<ScheduledFuture<*>?>(null)

        fun abort() {
            timer.getAndSet(null)?.cancel(false)
            readCredits.release(4)
            bodyQueue.offer(BodyChunk(ByteArray(0), true))
            runCatching { conn.get()?.disconnect() }
            runCatching { socket.get()?.close() }
            thread.get()?.interrupt()
        }
    }

    private val refs = AtomicInteger(1)
    private val closed = AtomicBoolean(false)
    private val active = ConcurrentHashMap<Long, ActiveCall>()
    private val hostSlots = ConcurrentHashMap<String, Semaphore>()
    private val readBufPool = ConcurrentLinkedQueue<ByteArray>()
    private val readBufPoolSize = AtomicInteger(0)

    private fun borrowReadBuf(): ByteArray {
        val reused = readBufPool.poll()
        if (reused != null) {
            readBufPoolSize.decrementAndGet()
            return reused
        }
        return ByteArray(64 * 1024)
    }

    private fun returnReadBuf(buf: ByteArray) {
        if (!closed.get() && readBufPoolSize.incrementAndGet() <= 32) {
            readBufPool.offer(buf)
        } else {
            readBufPoolSize.decrementAndGet()
        }
    }
    private val executor = ThreadPoolExecutor(
        0,
        Int.MAX_VALUE,
        30L,
        TimeUnit.SECONDS,
        SynchronousQueue(),
    ) { r -> Thread(r, "ExactLibHttp").apply { isDaemon = true } }
    private val schedulerLock = Any()
    @Volatile private var scheduler: ScheduledExecutorService? = null

    private fun getScheduler(): ScheduledExecutorService? {
        scheduler?.let { return it }
        synchronized(schedulerLock) {
            if (closed.get()) return null
            scheduler?.let { return it }
            val created = Executors.newSingleThreadScheduledExecutor { r ->
                Thread(r, "ExactLibHttpTimeout").apply { isDaemon = true }
            }
            scheduler = created
            return created
        }
    }

    private fun acquireRef(): Boolean {
        while (true) {
            val cur = refs.get()
            if (cur <= 0 || closed.get()) return false
            if (refs.compareAndSet(cur, cur + 1)) return true
        }
    }

    private fun releaseRef() {
        if (refs.decrementAndGet() == 0) {
            onRelease(poolCtx)
        }
    }

    override fun start(
        id: Long,
        head: ByteBuffer,
        bodyKind: Int,
        body: ByteBuffer,
        bodyOffset: Long,
        bodyLength: Long,
        destKind: Int,
        destPath: ByteBuffer,
        timeoutKind: Int,
        timeoutMs: Long,
        writes: Boolean,
    ) {
        val parsed = decodeLibraryHead(head)
        val bodyBytes = if (bodyKind == LIB_HTTP_BODY_BYTES || bodyKind == LIB_HTTP_BODY_FILE) {
            copyByteBuffer(body)
        } else {
            ByteArray(0)
        }
        val destPathStr = if (destKind == LIB_HTTP_DEST_FILE) {
            String(copyByteBuffer(destPath), StandardCharsets.UTF_8)
        } else {
            ""
        }
        if (!acquireRef()) return
        if (parsed == null) {
            try {
                deliverFailure(id, "malformed HTTP request")
            } finally {
                releaseRef()
            }
            return
        }
        val entry = ActiveCall(id)
        active[id] = entry
        val parsedUrl = runCatching { URL(parsed.url) }.getOrNull()
        val hostKey = if (parsedUrl != null) {
            val port = if (parsedUrl.port > 0) parsedUrl.port else parsedUrl.defaultPort
            "${parsedUrl.protocol.lowercase()}://${parsedUrl.host.lowercase()}:$port"
        } else {
            parsed.url
        }
        val slot = hostSlots.computeIfAbsent(hostKey) { Semaphore(CONNECTIONS_PER_HOST) }
        if (timeoutKind == 2) {
            val delay = timeoutMs.coerceAtLeast(1L)
            getScheduler()?.let { sched ->
                try {
                    val future = sched.schedule(
                        {
                            if (!entry.cancelled.get() && entry.timedOut.compareAndSet(false, true)) {
                                entry.abort()
                            }
                        },
                        delay,
                        TimeUnit.MILLISECONDS,
                    )
                    entry.timer.set(future)
                } catch (_: Throwable) {
                }
            }
        }
        try {
            executor.execute {
                var acquired = false
                entry.thread.set(Thread.currentThread())
                try {
                    slot.acquire()
                    acquired = true
                    runHop(
                        entry, parsed, parsedUrl, bodyKind, bodyBytes, bodyOffset, bodyLength,
                        destKind, destPathStr, timeoutKind, timeoutMs, writes,
                    )
                } catch (_: InterruptedException) {
                    if (!entry.cancelled.get() && !closed.get()) {
                        val why = if (entry.timedOut.get()) "The request timed out." else "The request was interrupted."
                        deliverFailure(id, why)
                    }
                } finally {
                    entry.thread.set(null)
                    if (acquired) slot.release()
                    entry.timer.getAndSet(null)?.cancel(false)
                    active.remove(id, entry)
                    releaseRef()
                }
            }
        } catch (t: Throwable) {
            entry.timer.getAndSet(null)?.cancel(false)
            active.remove(id, entry)
            try {
                if (!entry.cancelled.get() && !closed.get()) {
                    deliverFailure(id, t.message ?: "HTTP worker unavailable")
                }
            } finally {
                releaseRef()
            }
        }
    }

    override fun readNext(id: Long) {
        active[id]?.readCredits?.release()
    }

    override fun pushBody(id: Long, data: ByteBuffer, eof: Boolean) {
        val entry = active[id] ?: return
        entry.bodyQueue.offer(BodyChunk(copyByteBuffer(data), eof))
    }

    private fun runHop(
        entry: ActiveCall,
        parsed: DecodedLibraryHead,
        parsedUrl: URL?,
        bodyKind: Int,
        bodyBytes: ByteArray,
        bodyOffset: Long,
        bodyLength: Long,
        destKind: Int,
        destPathStr: String,
        timeoutKind: Int,
        timeoutMs: Long,
        writes: Boolean,
    ) {
        if (entry.cancelled.get() || closed.get()) return
        val hasBody = bodyKind == LIB_HTTP_BODY_STREAM ||
            bodyKind == LIB_HTTP_BODY_FILE ||
            bodyBytes.isNotEmpty()
        val sendsOutput = hasBody || (writes && parsed.method in setOf("POST", "PUT", "PATCH"))
        if (writes && !sendsOutput) {
            runOneShotEmptyWrite(entry, parsed, destKind, destPathStr, timeoutKind, timeoutMs)
            return
        }
        var conn: HttpURLConnection? = null
        try {
            conn = (parsedUrl ?: URL(parsed.url)).openConnection() as HttpURLConnection
            entry.conn.set(conn)
            if (entry.cancelled.get() || entry.timedOut.get() || closed.get()) {
                conn.disconnect()
                if (entry.timedOut.get() && !entry.cancelled.get() && !closed.get()) {
                    deliverFailure(entry.id, "The request timed out.")
                }
                return
            }
            conn.requestMethod = parsed.method
            conn.instanceFollowRedirects = false
            conn.useCaches = false
            when (timeoutKind) {
                1 -> {
                    conn.connectTimeout = 0
                    conn.readTimeout = 0
                }
                2 -> {
                    val limit = timeoutMs.coerceIn(1L, Int.MAX_VALUE.toLong()).toInt()
                    conn.connectTimeout = limit
                    conn.readTimeout = limit
                }
                else -> {
                    val idle = idleTimeoutMs.coerceIn(1L, Int.MAX_VALUE.toLong()).toInt()
                    conn.connectTimeout = idle
                    conn.readTimeout = idle
                }
            }
            for ((name, value) in parsed.headers) {
                conn.addRequestProperty(name, value)
            }
            if (sendsOutput) {
                conn.doOutput = true
                when (bodyKind) {
                    LIB_HTTP_BODY_STREAM -> {
                        if (bodyLength >= 0L) {
                            conn.setFixedLengthStreamingMode(bodyLength)
                        } else {
                            conn.setChunkedStreamingMode(0)
                        }
                        conn.outputStream.use { out ->
                            while (!entry.cancelled.get() && !entry.timedOut.get() && !closed.get()) {
                                onEvent(poolCtx, entry.id, LIB_HTTP_EV_BODY_WANT, 0, null, 65536L)
                                val chunk = entry.bodyQueue.take()
                                if (entry.cancelled.get() || entry.timedOut.get() || closed.get()) break
                                if (chunk.data.isNotEmpty()) {
                                    out.write(chunk.data)
                                    out.flush()
                                }
                                if (chunk.eof) break
                            }
                        }
                    }
                    LIB_HTTP_BODY_FILE -> {
                        val filePath = String(bodyBytes, StandardCharsets.UTF_8)
                        val file = File(filePath)
                        if (!file.isFile) {
                            deliverFailure(entry.id, "upload file does not exist: $filePath")
                            return
                        }
                        RandomAccessFile(file, "r").use { raf ->
                            val fileLen = raf.length()
                            val start = bodyOffset.coerceIn(0L, fileLen)
                            val toSend = if (bodyLength >= 0L) {
                                minOf(bodyLength, fileLen - start)
                            } else {
                                fileLen - start
                            }
                            conn.setFixedLengthStreamingMode(toSend)
                            raf.seek(start)
                            val buf = ByteArray(64 * 1024)
                            var left = toSend
                            conn.outputStream.use { out ->
                                while (left > 0L && !entry.cancelled.get() && !entry.timedOut.get() && !closed.get()) {
                                    val want = minOf(buf.size.toLong(), left).toInt()
                                    val n = raf.read(buf, 0, want)
                                    if (n < 0) throw IOException("unexpected EOF reading upload file")
                                    out.write(buf, 0, n)
                                    left -= n
                                }
                            }
                        }
                    }
                    else -> {
                        // Fixed-length streaming prevents HttpURLConnection from buffering and
                        // retrying writes when a reused keep-alive connection closes before replying.
                        conn.setFixedLengthStreamingMode(bodyBytes.size.toLong())
                        conn.outputStream.use { out ->
                            if (bodyBytes.isNotEmpty()) out.write(bodyBytes)
                        }
                    }
                }
            }
            if (entry.cancelled.get() || closed.get()) return
            if (entry.timedOut.get()) {
                deliverFailure(entry.id, "The request timed out.")
                return
            }

            val status = conn.responseCode
            val respHeaders = ArrayList<Pair<String, String>>()
            val headerMap = conn.headerFields
            if (headerMap != null) {
                for ((k, values) in headerMap) {
                    if (k == null || k.startsWith("X-Android-") || values == null) continue
                    for (v in values) {
                        if (v != null) respHeaders.add(k to v)
                    }
                }
            }
            val expectedLen = if (conn.contentEncoding == null) conn.contentLengthLong else -1L
            onEvent(poolCtx, entry.id, LIB_HTTP_EV_HEAD, status, encodeLibraryHeaders(respHeaders), 0L)

            val noBody = status == 204 || status == 304 || parsed.method.equals("HEAD", ignoreCase = true)
            val stream: InputStream? = if (noBody) {
                null
            } else if (status in 200..399) {
                conn.inputStream
            } else {
                conn.errorStream
            }

            if (destKind == LIB_HTTP_DEST_FILE) {
                streamToFile(entry, stream, destPathStr)
            } else {
                streamToChunks(entry, stream, expectedLen)
            }
        } catch (t: Throwable) {
            if (entry.cancelled.get() || closed.get()) return
            val msg = if (entry.timedOut.get()) {
                "The request timed out."
            } else {
                t.message ?: t.javaClass.simpleName
            }
            deliverFailure(entry.id, msg)
        } finally {
            entry.conn.set(null)
        }
    }

    private fun streamToFile(entry: ActiveCall, stream: InputStream?, destPathStr: String) {
        if (destPathStr.isEmpty()) {
            deliverFailure(entry.id, "missing download file path")
            return
        }
        val dest = File(destPathStr)
        dest.parentFile?.mkdirs()
        val part = File(dest.parentFile, ".${dest.name}.exact-part-${entry.id}")
        var written = 0L
        try {
            FileOutputStream(part).use { out ->
                if (stream != null) {
                    val buf = ByteArray(64 * 1024)
                    stream.use { input ->
                        while (!entry.cancelled.get() && !entry.timedOut.get() && !closed.get()) {
                            val n = input.read(buf)
                            if (n < 0) break
                            if (n > 0) {
                                out.write(buf, 0, n)
                                written += n
                            }
                        }
                    }
                }
                out.flush()
            }
            if (entry.cancelled.get() || closed.get()) {
                part.delete()
                return
            }
            if (entry.timedOut.get()) {
                part.delete()
                deliverFailure(entry.id, "The request timed out.")
                return
            }
            if (dest.exists()) dest.delete()
            if (!part.renameTo(dest)) {
                part.copyTo(dest, overwrite = true)
                part.delete()
            }
            onEvent(poolCtx, entry.id, LIB_HTTP_EV_FILE_DONE, 0, null, written)
        } catch (t: Throwable) {
            part.delete()
            throw t
        }
    }

    private fun streamToChunks(entry: ActiveCall, stream: InputStream?, expectedLen: Long) {
        if (stream == null) {
            if (!entry.cancelled.get() && !closed.get()) {
                onEvent(poolCtx, entry.id, LIB_HTTP_EV_CHUNK, 0, null, 1L)
            }
            return
        }
        val smallExact = expectedLen in 1L..65536L
        val buf = if (smallExact) ByteArray(expectedLen.toInt()) else borrowReadBuf()
        var remaining = expectedLen
        try {
            stream.use { input ->
                while (!entry.cancelled.get() && !entry.timedOut.get() && !closed.get()) {
                    entry.readCredits.acquire()
                    if (entry.cancelled.get() || entry.timedOut.get() || closed.get()) break
                    val n = input.read(buf)
                    if (entry.cancelled.get() || closed.get()) return
                    if (entry.timedOut.get()) {
                        deliverFailure(entry.id, "The request timed out.")
                        return
                    }
                    if (n < 0) {
                        onEvent(poolCtx, entry.id, LIB_HTTP_EV_CHUNK, 0, null, 1L)
                        return
                    }
                    if (n > 0) {
                        if (remaining >= 0L) remaining -= n
                        val done = expectedLen >= 0L && remaining <= 0L
                        val slice = if (smallExact && done && n == buf.size) {
                            buf
                        } else if (n == buf.size) {
                            buf.copyOf()
                        } else {
                            buf.copyOfRange(0, n)
                        }
                        onEvent(poolCtx, entry.id, LIB_HTTP_EV_CHUNK, 0, slice, if (done) 1L else 0L)
                        if (done) return
                    } else {
                        entry.readCredits.release()
                    }
                }
            }
        } finally {
            if (!smallExact) returnReadBuf(buf)
        }
        if (entry.timedOut.get() && !entry.cancelled.get() && !closed.get()) {
            deliverFailure(entry.id, "The request timed out.")
        }
    }

    /**
     * Sends an empty write (e.g. `DELETE` without a body) over a fresh single-use socket using the
     * system TLS stack so `HttpURLConnection` cannot transparently retry on a closed keep-alive
     * socket.
     */
    private fun runOneShotEmptyWrite(
        entry: ActiveCall,
        parsed: DecodedLibraryHead,
        destKind: Int,
        destPathStr: String,
        timeoutKind: Int,
        timeoutMs: Long,
    ) {
        var sock: Socket? = null
        try {
            val url = URL(parsed.url)
            val https = url.protocol.equals("https", ignoreCase = true)
            val port = if (url.port > 0) url.port else if (https) 443 else 80
            val timeout = when (timeoutKind) {
                1 -> 0
                2 -> timeoutMs.coerceIn(1L, Int.MAX_VALUE.toLong()).toInt()
                else -> idleTimeoutMs.coerceIn(1L, Int.MAX_VALUE.toLong()).toInt()
            }
            val raw = Socket()
            entry.socket.set(raw)
            sock = raw
            if (entry.cancelled.get() || closed.get()) return
            if (entry.timedOut.get()) throw IOException("The request timed out.")
            raw.connect(InetSocketAddress(url.host, port), timeout)
            raw.soTimeout = timeout
            sock = if (https) {
                val ssl = (SSLSocketFactory.getDefault() as SSLSocketFactory)
                    .createSocket(raw, url.host, port, true) as SSLSocket
                val params = ssl.sslParameters
                params.endpointIdentificationAlgorithm = "HTTPS"
                if (!url.host.contains(':') && !url.host.all { it.isDigit() || it == '.' }) {
                    params.serverNames = listOf(SNIHostName(url.host))
                }
                ssl.sslParameters = params
                entry.socket.set(ssl)
                ssl.startHandshake()
                ssl
            } else {
                raw
            }
            val target = url.file.ifEmpty { "/" }
            val defaultPort = if (https) 443 else 80
            val hostHeader = if (port == defaultPort) url.host else "${url.host}:$port"
            val req = StringBuilder()
            req.append(parsed.method).append(' ').append(target).append(" HTTP/1.1\r\n")
            req.append("Host: ").append(hostHeader).append("\r\n")
            req.append("Connection: close\r\n")
            for ((k, v) in parsed.headers) {
                req.append(k).append(": ").append(v).append("\r\n")
            }
            req.append("\r\n")
            val out = sock.getOutputStream()
            out.write(req.toString().toByteArray(StandardCharsets.ISO_8859_1))
            out.flush()

            val input = BufferedInputStream(sock.getInputStream())
            val headBytes = ByteArrayOutputStream()
            var matched = 0
            while (true) {
                val b = input.read()
                if (b < 0) throw IOException("connection closed before response headers")
                headBytes.write(b)
                matched = when {
                    (matched == 0 || matched == 2) && b == '\r'.code -> matched + 1
                    (matched == 1 || matched == 3) && b == '\n'.code -> matched + 1
                    b == '\r'.code -> 1
                    else -> 0
                }
                if (matched == 4) break
            }
            val lines = headBytes.toString("ISO-8859-1").split("\r\n")
            val statusParts = lines.firstOrNull()?.split(' ') ?: throw IOException("malformed status line")
            val status = statusParts.getOrNull(1)?.toIntOrNull() ?: throw IOException("malformed status code")
            val respHeaders = ArrayList<Pair<String, String>>()
            var contentLength = -1L
            var chunked = false
            for (i in 1 until lines.size) {
                val line = lines[i]
                val colon = line.indexOf(':')
                if (colon <= 0) continue
                val name = line.substring(0, colon).trim()
                val value = line.substring(colon + 1).trim()
                respHeaders.add(name to value)
                if (name.equals("content-length", ignoreCase = true)) {
                    contentLength = value.toLongOrNull() ?: -1L
                } else if (name.equals("transfer-encoding", ignoreCase = true) &&
                    value.contains("chunked", ignoreCase = true)
                ) {
                    chunked = true
                }
            }
            onEvent(poolCtx, entry.id, LIB_HTTP_EV_HEAD, status, encodeLibraryHeaders(respHeaders), 0L)
            val bodyStream: InputStream? = if (status == 204 || status == 304) {
                null
            } else if (chunked) {
                ChunkedInputStream(input)
            } else if (contentLength >= 0L) {
                LimitedInputStream(input, contentLength)
            } else {
                input
            }
            if (destKind == LIB_HTTP_DEST_FILE) {
                streamToFile(entry, bodyStream, destPathStr)
            } else {
                streamToChunks(entry, bodyStream, if (chunked) -1L else contentLength)
            }
        } catch (t: Throwable) {
            if (entry.cancelled.get() || closed.get()) return
            val msg = if (entry.timedOut.get()) {
                "The request timed out."
            } else {
                t.message ?: t.javaClass.simpleName
            }
            deliverFailure(entry.id, msg)
        } finally {
            entry.socket.set(null)
            runCatching { sock?.close() }
        }
    }

    private fun deliverFailure(id: Long, message: String) {
        onEvent(poolCtx, id, LIB_HTTP_EV_FAILED, 0, message.toByteArray(StandardCharsets.UTF_8), 0L)
    }

    override fun cancel(id: Long) {
        val entry = active.remove(id) ?: return
        entry.cancelled.set(true)
        entry.abort()
    }

    override fun close() {
        if (!closed.compareAndSet(false, true)) return
        val entries = ArrayList<ActiveCall>()
        for (entry in active.values) entries.add(entry)
        active.clear()
        for (entry in entries) {
            entry.cancelled.set(true)
            entry.abort()
        }
        synchronized(schedulerLock) {
            scheduler?.shutdownNow()
            scheduler = null
        }
        executor.shutdownNow()
        releaseRef()
    }
}

private class LimitedInputStream(
    private val inner: InputStream,
    private var remaining: Long,
) : InputStream() {
    override fun read(): Int {
        if (remaining <= 0L) return -1
        val b = inner.read()
        if (b < 0) throw IOException("truncated response body")
        remaining -= 1
        return b
    }

    override fun read(b: ByteArray, off: Int, len: Int): Int {
        if (remaining <= 0L) return -1
        val n = inner.read(b, off, minOf(len.toLong(), remaining).toInt())
        if (n < 0) throw IOException("truncated response body")
        remaining -= n
        return n
    }
}

private class ChunkedInputStream(private val inner: BufferedInputStream) : InputStream() {
    private var chunkLeft = 0
    private var eof = false

    private fun readLine(): String {
        val line = ByteArrayOutputStream()
        while (true) {
            val b = inner.read()
            if (b < 0) throw IOException("truncated chunked body")
            if (b == '\n'.code) break
            if (b != '\r'.code) line.write(b)
        }
        return line.toString("ISO-8859-1")
    }

    private fun nextChunk(): Boolean {
        val sizeText = readLine().substringBefore(';').trim()
        val size = sizeText.toIntOrNull(16) ?: throw IOException("invalid chunk size")
        if (size == 0) {
            eof = true
            return false
        }
        chunkLeft = size
        return true
    }

    override fun read(): Int {
        val one = ByteArray(1)
        val n = read(one, 0, 1)
        return if (n < 0) -1 else one[0].toInt() and 0xFF
    }

    override fun read(b: ByteArray, off: Int, len: Int): Int {
        if (eof) return -1
        if (chunkLeft == 0 && !nextChunk()) return -1
        val n = inner.read(b, off, minOf(len, chunkLeft))
        if (n < 0) throw IOException("truncated chunk")
        chunkLeft -= n
        if (chunkLeft == 0) readLine()
        return n
    }
}
