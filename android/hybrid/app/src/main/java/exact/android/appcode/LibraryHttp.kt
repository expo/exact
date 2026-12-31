package exact.android

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import android.os.ext.SdkExtensions
import java.io.BufferedInputStream
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.net.HttpURLConnection
import java.net.InetSocketAddress
import java.net.Socket
import java.net.URL
import javax.net.ssl.SNIHostName
import javax.net.ssl.SSLSocket
import javax.net.ssl.SSLSocketFactory
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.charset.StandardCharsets
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executors
import java.util.concurrent.ScheduledExecutorService
import java.util.concurrent.ScheduledFuture
import java.util.concurrent.Semaphore
import java.util.concurrent.SynchronousQueue
import java.util.concurrent.ThreadPoolExecutor
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicReference

internal const val LIBRARY_HTTP = true

internal const val LIBRARY_HTTP_DEFAULT_IDLE_MS = 60_000L

// HTTP/1.1 has one request on a connection at a time. Opening more than about 100 at once slows a
// first burst.
private const val CONNECTIONS_PER_HOST = 100

internal object LibraryHttpNative {
    @JvmStatic
    external fun install(handle: Long, factory: LibraryHttpFactory)

    @JvmStatic
    external fun complete(
        poolCtx: Long,
        id: Long,
        ok: Boolean,
        status: Int,
        headers: ByteArray?,
        body: ByteArray?,
    )

    @JvmStatic
    external fun release(poolCtx: Long)
}

internal fun createLibraryHttpFactory(context: Context): Any? {
    val app = context.applicationContext
    return object : LibraryHttpFactory(app) {
        override fun open(poolCtx: Long) = SettledPool(super.open(poolCtx)) { app.flushSettings() }
    }
}

internal fun installLibraryHttp(handle: Long, context: Context) {
    LibraryHttpNative.install(handle, createLibraryHttpFactory(context) as LibraryHttpFactory)
}

internal typealias LibraryHttpComplete =
    (poolCtx: Long, id: Long, ok: Boolean, status: Int, headers: ByteArray?, body: ByteArray?) -> Unit

internal typealias LibraryHttpRelease = (poolCtx: Long) -> Unit

/** One pooled asynchronous HTTP client belonging to one opened app library (LLP 1279, P12). */
internal interface LibraryHttpPool {
    fun start(
        id: Long,
        head: ByteBuffer,
        body: ByteBuffer,
        timeoutKind: Int,
        timeoutMs: Long,
        writes: Boolean,
    )

    fun cancel(id: Long)

    fun close()
}

/** Starts each write to a server after [first]. */
internal class SettledPool(private val pool: LibraryHttpPool, private val first: () -> Unit) : LibraryHttpPool by pool {
    override fun start(id: Long, head: ByteBuffer, body: ByteBuffer, timeoutKind: Int, timeoutMs: Long, writes: Boolean) {
        if (writes) first()
        pool.start(id, head, body, timeoutKind, timeoutMs, writes)
    }
}

internal open class LibraryHttpFactory(
    private val appContext: Context,
    private val onComplete: LibraryHttpComplete = LibraryHttpNative::complete,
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
                return PlatformLibraryHttpEngine(appContext, poolCtx, onComplete, onRelease)
            } catch (_: Throwable) {
            }
        }
        return UrlConnectionLibraryHttpPool(poolCtx, onComplete, onRelease)
    }
}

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
 * Fallback pooled client for API 29-30 (where `android.net.http.HttpEngine` is absent) and JVM
 * unit tests. Uses an unbounded scaling thread pool owned by the opening and shut down with it.
 * Redirects are never followed by `HttpURLConnection`; writes stream with fixed length (or a fresh
 * socket for empty writes) so neither Android's `HttpURLConnection` implementation nor the JDK
 * retries a write on a closed keep-alive connection.
 */
internal class UrlConnectionLibraryHttpPool(
    private val poolCtx: Long,
    private val onComplete: LibraryHttpComplete,
    private val onRelease: LibraryHttpRelease,
    private val idleTimeoutMs: Long = LIBRARY_HTTP_DEFAULT_IDLE_MS,
) : LibraryHttpPool {
    private class ActiveCall(val id: Long) {
        val cancelled = AtomicBoolean(false)
        val timedOut = AtomicBoolean(false)
        val conn = AtomicReference<HttpURLConnection?>(null)
        val socket = AtomicReference<Socket?>(null)
        val thread = AtomicReference<Thread?>(null)
        val timer = AtomicReference<ScheduledFuture<*>?>(null)

        fun abort() {
            timer.getAndSet(null)?.cancel(false)
            runCatching { conn.get()?.disconnect() }
            runCatching { socket.get()?.close() }
            thread.get()?.interrupt()
        }
    }

    private val refs = AtomicInteger(1)
    private val closed = AtomicBoolean(false)
    private val active = ConcurrentHashMap<Long, ActiveCall>()
    private val hostSlots = ConcurrentHashMap<String, Semaphore>()
    private val executor = ThreadPoolExecutor(
        0,
        Int.MAX_VALUE,
        30L,
        TimeUnit.SECONDS,
        SynchronousQueue(),
    ) { r -> Thread(r, "ExactLibHttp").apply { isDaemon = true } }
    private val scheduler: ScheduledExecutorService = Executors.newSingleThreadScheduledExecutor { r ->
        Thread(r, "ExactLibHttpTimeout").apply { isDaemon = true }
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
        body: ByteBuffer,
        timeoutKind: Int,
        timeoutMs: Long,
        writes: Boolean,
    ) {
        val parsed = decodeLibraryHead(head)
        val bodyBytes = copyByteBuffer(body)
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
        val hostKey = runCatching {
            val u = URL(parsed.url)
            val port = if (u.port > 0) u.port else u.defaultPort
            "${u.protocol.lowercase()}://${u.host.lowercase()}:$port"
        }.getOrDefault(parsed.url)
        val slot = hostSlots.computeIfAbsent(hostKey) { Semaphore(CONNECTIONS_PER_HOST) }
        if (timeoutKind == 2) {
            val delay = timeoutMs.coerceAtLeast(1L)
            try {
                val future = scheduler.schedule(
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
        try {
            executor.execute {
                var acquired = false
                entry.thread.set(Thread.currentThread())
                try {
                    slot.acquire()
                    acquired = true
                    runHop(entry, parsed, bodyBytes, timeoutKind, timeoutMs, writes)
                } catch (_: InterruptedException) {
                    // `abort` of the request that used this thread before can also interrupt it.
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

    private fun runHop(
        entry: ActiveCall,
        parsed: DecodedLibraryHead,
        bodyBytes: ByteArray,
        timeoutKind: Int,
        timeoutMs: Long,
        writes: Boolean,
    ) {
        if (entry.cancelled.get() || closed.get()) return
        val sendsOutput = bodyBytes.isNotEmpty() ||
            (writes && parsed.method in setOf("POST", "PUT", "PATCH"))
        if (writes && !sendsOutput) {
            runOneShotEmptyWrite(entry, parsed, timeoutKind, timeoutMs)
            return
        }
        var conn: HttpURLConnection? = null
        try {
            conn = URL(parsed.url).openConnection() as HttpURLConnection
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
            // Fixed-length streaming prevents HttpURLConnection from buffering and retrying writes
            // when a reused keep-alive connection closes before replying.
            if (sendsOutput) {
                conn.doOutput = true
                conn.setFixedLengthStreamingMode(bodyBytes.size.toLong())
                conn.outputStream.use { out ->
                    if (bodyBytes.isNotEmpty()) out.write(bodyBytes)
                }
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
            val body = if (status == 204 || status == 304 || parsed.method.equals("HEAD", ignoreCase = true)) {
                ByteArray(0)
            } else {
                val stream = if (status in 200..399) conn.inputStream else conn.errorStream
                if (stream == null) {
                    ByteArray(0)
                } else {
                    val out = ByteArrayOutputStream(8192)
                    val buf = ByteArray(16384)
                    stream.use { input ->
                        while (true) {
                            if (entry.cancelled.get() || entry.timedOut.get() || closed.get()) {
                                break
                            }
                            val n = input.read(buf)
                            if (n <= 0) break
                            out.write(buf, 0, n)
                        }
                    }
                    out.toByteArray()
                }
            }
            if (entry.cancelled.get() || closed.get()) return
            if (entry.timedOut.get()) {
                deliverFailure(entry.id, "The request timed out.")
                return
            }
            onComplete(poolCtx, entry.id, true, status, encodeLibraryHeaders(respHeaders), body)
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

    /**
     * Sends an empty write (e.g. `DELETE` without a body) over a fresh single-use socket using the
     * system TLS stack so `HttpURLConnection` cannot transparently retry on a closed keep-alive
     * socket. Used only by the API 29-30 fallback.
     */
    private fun runOneShotEmptyWrite(
        entry: ActiveCall,
        parsed: DecodedLibraryHead,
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
            val body = if (status == 204 || status == 304) {
                ByteArray(0)
            } else if (chunked) {
                readChunkedBody(input)
            } else if (contentLength >= 0L) {
                val buf = ByteArrayOutputStream(contentLength.coerceAtMost(65536L).toInt())
                val tmp = ByteArray(16384)
                var remaining = contentLength
                while (remaining > 0L) {
                    val n = input.read(tmp, 0, minOf(tmp.size.toLong(), remaining).toInt())
                    if (n < 0) throw IOException("truncated response body")
                    buf.write(tmp, 0, n)
                    remaining -= n
                }
                buf.toByteArray()
            } else {
                val buf = ByteArrayOutputStream()
                val tmp = ByteArray(16384)
                while (true) {
                    val n = input.read(tmp)
                    if (n < 0) break
                    buf.write(tmp, 0, n)
                }
                buf.toByteArray()
            }
            if (entry.cancelled.get() || closed.get()) return
            if (entry.timedOut.get()) {
                deliverFailure(entry.id, "The request timed out.")
                return
            }
            onComplete(poolCtx, entry.id, true, status, encodeLibraryHeaders(respHeaders), body)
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

    private fun readChunkedBody(input: BufferedInputStream): ByteArray {
        val out = ByteArrayOutputStream()
        fun readLine(): String {
            val line = ByteArrayOutputStream()
            while (true) {
                val b = input.read()
                if (b < 0) throw IOException("truncated chunked body")
                if (b == '\n'.code) break
                if (b != '\r'.code) line.write(b)
            }
            return line.toString("ISO-8859-1")
        }
        val tmp = ByteArray(16384)
        while (true) {
            val sizeText = readLine().substringBefore(';').trim()
            val size = sizeText.toIntOrNull(16) ?: throw IOException("invalid chunk size")
            if (size == 0) break
            var left = size
            while (left > 0) {
                val n = input.read(tmp, 0, minOf(tmp.size, left))
                if (n < 0) throw IOException("truncated chunk")
                out.write(tmp, 0, n)
                left -= n
            }
            readLine()
        }
        return out.toByteArray()
    }

    private fun deliverFailure(id: Long, message: String) {
        onComplete(poolCtx, id, false, 0, null, message.toByteArray(StandardCharsets.UTF_8))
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
        scheduler.shutdownNow()
        executor.shutdownNow()
        releaseRef()
    }
}
