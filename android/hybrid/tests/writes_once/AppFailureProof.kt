package exact.android

import android.content.Context
import java.io.File
import java.io.BufferedInputStream
import java.net.InetAddress
import java.net.ServerSocket
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicLong
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread

internal const val ROOT_SETTINGS = false
internal inline fun Context.flushSettings() {}
interface AuthFenceWaker

/** The factory's background-transfer boundary is outside these foreground requests. */
internal open class LibraryTransferOpener(protected val appContext: Context)

internal class AppFailureBackend : HttpBackend {
    private val client = AppHttpClient()
    private var next = 0L

    override fun execute(
        method: String, url: String, headers: List<Pair<String, String>>, body: ByteArray,
        maxBytes: Int, priority: Int, onDone: (HttpReply) -> Unit,
    ): HttpCallHandle {
        val id = ++next
        fun step(kind: Int, bytes: ByteArray = ByteArray(0)) = client.step(kind, id, ByteBuffer.wrap(bytes))
        try {
            val frame = ByteBuffer.allocate(1024).putLong(body.size.toLong()).put(4)
                .put(byteArrayOf(127, 0, 0, 1)).order(ByteOrder.LITTLE_ENDIAN)
                .putInt(1).putLong(id).putInt(0)
            for (text in listOf(method, url)) frame.putInt(text.length).put(text.toByteArray())
            frame.putInt(0).putInt(0)
            step(0, frame.array().copyOf(frame.position()))
            if (body.isNotEmpty()) step(1, body)
            val head = ByteBuffer.wrap(step(2)!!).order(ByteOrder.LITTLE_ENDIAN)
            check(head.int > 0)
            fun text() = String(ByteArray(head.int).also(head::get))
            val name = text()
            val value = text()
            if (name == ":status") {
                onDone(HttpReply(value.toInt(), emptyList(), ByteArray(0)))
            } else {
                check(name == ":error") { "app failure tag: $name" }
                onDone(HttpReply(0, emptyList(), null, HTTP_FAIL_NETWORK))
            }
        } finally {
            step(4)
        }
        return object : HttpCallHandle { override fun cancel() {} }
    }
}

internal class LibraryFailureBackend(
    context: Context? = null,
    private val bodyKind: Int = LIB_HTTP_BODY_BYTES,
) : HttpBackend {
    private class Pending(val done: (HttpReply) -> Unit) {
        @Volatile var status = 0
    }
    private val next = AtomicLong()
    private val pending = ConcurrentHashMap<Long, Pending>()
    private val file = if (bodyKind == LIB_HTTP_BODY_FILE) {
        File.createTempFile("exact-empty-write", ".bin", if (System.getProperty("java.vm.name") == "Dalvik")
            File("/data/local/tmp") else File(System.getProperty("java.io.tmpdir")))
    } else null
    private lateinit var pool: LibraryHttpPool
    private val events: LibraryHttpEvent = { _, id, kind, status, _, extra ->
        when (kind) {
            LIB_HTTP_EV_HEAD -> pending[id]?.status = status
            LIB_HTTP_EV_CHUNK -> {
                if (extra != 0L) {
                    pending.remove(id)?.let { it.done(HttpReply(it.status, emptyList(), ByteArray(0))) }
                } else pool.readNext(id)
            }
            LIB_HTTP_EV_BODY_WANT -> pending.remove(id)?.done?.invoke(
                HttpReply(0, emptyList(), null, HTTP_FAIL_NETWORK, "empty stream asks for body"))
            LIB_HTTP_EV_FAILED -> {
                val failure = when (status) {
                    10 -> HTTP_FAIL_UNSENT
                    NET_ERR_TIMEOUT -> HTTP_FAIL_TIMEOUT
                    else -> HTTP_FAIL_NETWORK
                }
                pending.remove(id)?.done?.invoke(HttpReply(0, emptyList(), null, failure))
            }
        }
    }
    init {
        pool = if (context == null) UrlConnectionLibraryHttpPool(1, events, {})
            else PlatformLibraryHttpEngine(context, 1, events, {})
    }

    override fun execute(
        method: String, url: String, headers: List<Pair<String, String>>, body: ByteArray,
        maxBytes: Int, priority: Int, onDone: (HttpReply) -> Unit,
    ): HttpCallHandle = executeWithin(0, method, url, headers, body, false, maxBytes, priority, { false }, onDone)

    override fun executeWithin(
        limitMs: Int, method: String, url: String, headers: List<Pair<String, String>>, body: ByteArray,
        writes: Boolean, maxBytes: Int, priority: Int, withdrawn: () -> Boolean, onDone: (HttpReply) -> Unit,
    ): HttpCallHandle {
        val id = next.incrementAndGet()
        pending[id] = Pending(onDone)
        val head = ByteBuffer.allocate(12 + url.length + method.length).order(ByteOrder.LITTLE_ENDIAN)
        for (text in listOf(url, method)) head.putInt(text.length).put(text.toByteArray())
        head.putInt(0).flip()
        val kind = if (method == "GET" && body.isEmpty()) LIB_HTTP_BODY_NONE else bodyKind
        val bytes = if (kind == LIB_HTTP_BODY_FILE) file!!.path.toByteArray() else body
        pool.start(id, head, kind, ByteBuffer.wrap(bytes), 0, body.size.toLong(),
            LIB_HTTP_DEST_STREAM, ByteBuffer.allocate(0), 0, 0, writes)
        if (kind == LIB_HTTP_BODY_STREAM) pool.pushBody(id, ByteBuffer.wrap("ignored".toByteArray()), false)
        return object : HttpCallHandle { override fun cancel() = pool.cancel(id) }
    }

    override fun shutdown() {
        pool.close()
        file?.let { check(it.delete()) }
    }
}

internal fun emptyUploads(context: Context?) {
    for (kind in listOf(LIB_HTTP_BODY_STREAM, LIB_HTTP_BODY_FILE)) {
        val backend = LibraryFailureBackend(context, kind)
        try {
            ServerSocket(0, 1, InetAddress.getByName("127.0.0.1")).use { server ->
                server.soTimeout = 20_000
                val served = CompletableFuture<Unit>()
                thread(isDaemon = true) {
                    try {
                        server.accept().use { socket ->
                            socket.soTimeout = 20_000
                            val input = BufferedInputStream(socket.getInputStream())
                            val header = StringBuilder()
                            while (!header.endsWith("\r\n\r\n")) {
                                val byte = input.read()
                                check(byte >= 0)
                                header.append(byte.toChar())
                            }
                            val text = header.toString().lowercase()
                            check("content-length: 0\r\n" in text && "transfer-encoding" !in text &&
                                "connection: close\r\n" in text) { "empty upload $kind: $text" }
                            socket.getOutputStream().write("HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n".toByteArray())
                            check(input.read() == -1) { "empty upload $kind: unexpected body" }
                            served.complete(Unit)
                        }
                    } catch (error: Throwable) { served.completeExceptionally(error) }
                }
                val result = CompletableFuture<HttpReply>()
                backend.executeWithin(0, "POST", "http://127.0.0.1:${server.localPort}/empty", emptyList(),
                    ByteArray(0), true, 1024, HTTP_PRIORITY_HIGH, { false }) { result.complete(it) }
                val reply = result.get(20, TimeUnit.SECONDS)
                check(reply.status == 200) { "empty upload $kind: ${reply.status} ${reply.failureMessage}" }
                served.get(20, TimeUnit.SECONDS)
            }
        } finally { backend.shutdown() }
    }
}
