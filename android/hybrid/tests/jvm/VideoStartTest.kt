package exact.android

import com.sun.net.httpserver.HttpServer
import java.net.HttpURLConnection
import java.net.InetSocketAddress
import java.net.URI
import java.net.URL
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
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
        val origin = URI("https://cdn.example.com/master.m3u8")
        fun ordered(host: String) = orderMaster(
            origin, master.replace("HTTP://${root.authority}", "https://$host"), 960, 540, 2,
        )
        check(ordered("CDN.EXAMPLE.COM:443") != null)
        check(ordered("cdn.example.com:444") == null)
        check(ordered("other.example.com") == null)
        check(ordered("user@cdn.example.com") == null)

        val player = StartPlayer()
        val requests = AtomicInteger()
        server.createContext("/feed/") { exchange ->
            requests.incrementAndGet()
            val body = master.toByteArray()
            exchange.sendResponseHeaders(200, body.size.toLong())
            exchange.responseBody.use { it.write(body) }
        }
        val fetching = CountDownLatch(1)
        val finish = CountDownLatch(1)
        server.createContext("/slow") { exchange ->
            fetching.countDown()
            finish.await(5, TimeUnit.SECONDS)
            exchange.close()
        }
        server.start()
        try {
            val uri = root.resolve("master.m3u8")
            check(player.firstVariant(uri, 960, 540, 2) { true } == null)
            check(requests.get() == 0)
            check(player.firstVariant(uri, 960, 540, 2) { requests.get() > 0 } == null)
            check(player.firstVariant(uri, 200, 200, 2) { false } == null)
            for ((width, fit, first) in listOf(Triple(960, 2, 540), Triple(640, 2, 360), Triple(320, 3, 540))) {
                val ordered = checkNotNull(player.firstVariant(uri, width, 540, fit) { false })
                lateinit var reader: Thread
                var received = ""
                player.serveMaster(ordered, uri.toString()) { url ->
                    reader = thread {
                        val probe = URL(url).openConnection() as HttpURLConnection
                        probe.requestMethod = "HEAD"
                        check(probe.responseCode == 200 && probe.contentLength == ordered.toByteArray().size)
                        check(probe.inputStream.use { it.read() } == -1)
                        received = URL(url).readText()
                    }
                }
                reader.join(5000)
                val links = received.lines().filter { it.startsWith("http") }
                check(links.first() == "${root}$first.m3u8?clip=1")
                check(links.sorted() == sizes.sorted().map { "${root}$it.m3u8?clip=1" })
            }
            val slow = StartPlayer()
            val fetch = thread {
                try {
                    slow.firstVariant(root.resolve("/slow"), 960, 540, 2) { false }
                } catch (_: java.io.IOException) {
                    // The server has the request but never sends a response.
                }
            }
            check(fetching.await(5, TimeUnit.SECONDS))
            slow.release()
            fetch.join(1000)
            check(!fetch.isAlive) { "released player still fetching a master" }

            val listening = CountDownLatch(1)
            val worker = thread {
                player.serveMaster(master, uri.toString()) { url ->
                    check(url != uri.toString())
                    listening.countDown()
                }
            }
            check(listening.await(5, TimeUnit.SECONDS))
            player.release()
            worker.join(1000)
            check(!worker.isAlive) { "released player still waiting for a master request" }
        } finally {
            finish.countDown()
            server.stop(0)
        }
        println("VideoStartTest passed")
    }
}
