package exact.android

import com.sun.net.httpserver.HttpServer
import java.net.InetSocketAddress
import java.net.URI
import java.net.URL
import java.util.concurrent.atomic.AtomicInteger
import kotlin.concurrent.thread

object VideoStartTest {
    @JvmStatic fun main(args: Array<String>) {
        val server = HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0)
        val root = URI("http://127.0.0.1:${server.address.port}/feed/")
        val sizes = listOf(180, 540, 360)
        val master = "#EXTM3U\n" + sizes.joinToString("") {
            val path = if (it == 540) root.toString().replace("http:", "HTTP:") else ""
            "#EXT-X-STREAM-INF:BANDWIDTH=${it * 5000},RESOLUTION=${it * 16 / 9}x$it\n$path$it.m3u8?clip=1\n"
        }
        val requests = AtomicInteger()
        server.createContext("/feed/") { exchange ->
            requests.incrementAndGet()
            val body = master.toByteArray()
            exchange.sendResponseHeaders(200, body.size.toLong())
            exchange.responseBody.use { it.write(body) }
        }
        server.start()
        try {
            val uri = root.resolve("master.m3u8")
            check(firstVariant(uri, 960, 540, 2) { true } == null)
            check(requests.get() == 0)
            check(firstVariant(uri, 960, 540, 2) { requests.get() > 0 } == null)
            check(firstVariant(uri, 200, 200, 2) { false } == null)
            for ((width, fit, first) in listOf(Triple(960, 2, 540), Triple(640, 2, 360), Triple(320, 3, 540))) {
                val ordered = checkNotNull(firstVariant(uri, width, 540, fit) { false })
                lateinit var reader: Thread
                var received = ""
                serveMaster(ordered, uri.toString()) { url ->
                    reader = thread { received = URL(url).readText() }
                }
                reader.join(5000)
                val links = received.lines().filter { it.startsWith("http") }
                check(links.first() == "${root}$first.m3u8?clip=1")
                check(links.sorted() == sizes.sorted().map { "${root}$it.m3u8?clip=1" })
            }
        } finally {
            server.stop(0)
        }
        println("VideoStartTest passed")
    }
}
