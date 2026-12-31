package exact.android

import java.io.BufferedInputStream
import java.io.ByteArrayOutputStream
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.charset.StandardCharsets
import java.util.concurrent.CompletableFuture
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import kotlin.concurrent.thread

/** Stands in for `SettingsStub.kt`, whose class the build of an app without settings removes. */
internal const val ROOT_SETTINGS = false

internal fun android.content.Context.flushSettings() = Unit

object LibraryHttpTest {
    private val loopback = InetAddress.getByAddress(byteArrayOf(127, 0, 0, 1))

    private data class Reply(
        val ok: Boolean,
        val status: Int,
        val headers: List<Pair<String, String>>,
        val body: ByteArray,
    )

    private fun encodeHead(
        url: String,
        method: String,
        headers: List<Pair<String, String>> = emptyList(),
    ): ByteBuffer {
        val pairs = ArrayList<ByteArray>()
        fun addStr(s: String) {
            val b = s.toByteArray(StandardCharsets.UTF_8)
            pairs.add(b)
        }
        addStr(url)
        addStr(method)
        for ((k, v) in headers) {
            addStr(k)
            addStr(v)
        }
        var total = 4 + pairs.sumOf { 4 + it.size }
        val buf = ByteBuffer.allocate(total).order(ByteOrder.LITTLE_ENDIAN)
        buf.putInt(pairs[0].size).put(pairs[0])
        buf.putInt(pairs[1].size).put(pairs[1])
        buf.putInt(headers.size)
        for (i in 2 until pairs.size) {
            buf.putInt(pairs[i].size).put(pairs[i])
        }
        buf.flip()
        return buf
    }

    private fun decodeHeaders(bytes: ByteArray?): List<Pair<String, String>> {
        if (bytes == null || bytes.isEmpty()) return emptyList()
        val buf = ByteBuffer.wrap(bytes).order(ByteOrder.LITTLE_ENDIAN)
        val count = buf.int
        val out = ArrayList<Pair<String, String>>(count)
        repeat(count) {
            val kLen = buf.int
            val k = ByteArray(kLen).also(buf::get).toString(StandardCharsets.UTF_8)
            val vLen = buf.int
            val v = ByteArray(vLen).also(buf::get).toString(StandardCharsets.UTF_8)
            out.add(k to v)
        }
        return out
    }

    private data class Req(val method: String, val path: String, val body: ByteArray)

    private fun readRequest(input: BufferedInputStream): Req? {
        val head = ByteArrayOutputStream()
        var matched = 0
        while (true) {
            val b = input.read()
            if (b < 0) return null
            head.write(b)
            matched = when {
                (matched == 0 || matched == 2) && b == '\r'.code -> matched + 1
                (matched == 1 || matched == 3) && b == '\n'.code -> matched + 1
                b == '\r'.code -> 1
                else -> 0
            }
            if (matched == 4) break
        }
        val lines = head.toString("ISO-8859-1").split("\r\n")
        val first = lines[0].split(" ")
        if (first.size < 2) return null
        var contentLength = 0
        for (i in 1 until lines.size) {
            val idx = lines[i].indexOf(':')
            if (idx > 0 && lines[i].substring(0, idx).equals("content-length", ignoreCase = true)) {
                contentLength = lines[i].substring(idx + 1).trim().toIntOrNull() ?: 0
            }
        }
        val body = ByteArray(contentLength)
        var got = 0
        while (got < contentLength) {
            val n = input.read(body, got, contentLength - got)
            if (n < 0) return null
            got += n
        }
        return Req(first[0], first[1], body)
    }

    private fun makePool(idleMs: Long = 60_000L): Triple<UrlConnectionLibraryHttpPool, ConcurrentHashMap<Long, CompletableFuture<Reply>>, AtomicInteger> {
        val futures = ConcurrentHashMap<Long, CompletableFuture<Reply>>()
        val releases = AtomicInteger(0)
        val pool = UrlConnectionLibraryHttpPool(
            poolCtx = 42L,
            onComplete = { ctx, id, ok, status, headers, body ->
                check(ctx == 42L)
                futures.remove(id)?.complete(
                    Reply(ok, status, decodeHeaders(headers), body ?: ByteArray(0)),
                )
            },
            onRelease = { ctx ->
                check(ctx == 42L)
                releases.incrementAndGet()
            },
            idleTimeoutMs = idleMs,
        )
        return Triple(pool, futures, releases)
    }

    private fun send(
        pool: UrlConnectionLibraryHttpPool,
        futures: ConcurrentHashMap<Long, CompletableFuture<Reply>>,
        id: Long,
        url: String,
        method: String = "GET",
        body: ByteArray = ByteArray(0),
        timeoutKind: Int = 0,
        timeoutMs: Long = 0L,
        writes: Boolean = method !in setOf("GET", "HEAD", "OPTIONS"),
    ): CompletableFuture<Reply> {
        val f = CompletableFuture<Reply>()
        futures[id] = f
        pool.start(id, encodeHead(url, method), ByteBuffer.wrap(body), timeoutKind, timeoutMs, writes)
        return f
    }

    @JvmStatic
    fun main(args: Array<String>) {
        verifyConcurrentLargeAndRelease()
        verifyNoRedirectAndWriteAtMostOnce()
        verifyTimeouts()
        verifySettled()
        println("LibraryHttpTest passed")
    }

    private fun verifySettled() {
        val seen = mutableListOf<String>()
        val pool = SettledPool(
            object : LibraryHttpPool {
                override fun start(
                    id: Long, head: ByteBuffer, body: ByteBuffer, timeoutKind: Int, timeoutMs: Long, writes: Boolean,
                ) {
                    seen += "start $id"
                }
                override fun cancel(id: Long) = Unit
                override fun close() = Unit
            },
        ) { seen += "settings" }
        val none = ByteBuffer.allocate(0)
        pool.start(1, none, none, 0, 0, writes = false)
        pool.start(2, none, none, 0, 0, writes = true)
        check(seen == listOf("start 1", "settings", "start 2")) { "$seen" }
    }

    private fun verifyConcurrentLargeAndRelease() {
        val stop = AtomicBoolean(false)
        val accepted = AtomicInteger(0)
        val server = ServerSocket(0, 256, loopback)
        val port = server.localPort
        val acceptThread = thread(isDaemon = true) {
            while (!stop.get()) {
                val sock = try {
                    server.accept()
                } catch (_: Throwable) {
                    break
                }
                accepted.incrementAndGet()
                thread(isDaemon = true) {
                    sock.use { s ->
                        val input = BufferedInputStream(s.getInputStream())
                        val out = s.getOutputStream()
                        while (true) {
                            val req = readRequest(input) ?: break
                            if (req.path == "/big") {
                                val big = ByteArray((16 shl 20) + 4096) { 'B'.code.toByte() }
                                out.write("HTTP/1.1 200 OK\r\nContent-Length: ${big.size}\r\n\r\n".toByteArray())
                                out.write(big)
                                out.flush()
                            } else {
                                val resp = req.path.toByteArray()
                                out.write("HTTP/1.1 200 OK\r\nContent-Length: ${resp.size}\r\n\r\n".toByteArray())
                                out.write(resp)
                                out.flush()
                            }
                        }
                    }
                }
            }
        }

        val (pool, futures, releases) = makePool()
        val pending = (1L..200L).map { i ->
            i to send(pool, futures, i, "http://127.0.0.1:$port/r/$i")
        }
        for ((i, f) in pending) {
            val r = f.get(15, TimeUnit.SECONDS)
            check(r.ok && r.status == 200) { "req $i failed: $r" }
            check(r.body.toString(StandardCharsets.UTF_8) == "/r/$i")
        }
        check(accepted.get() < 200) { "expected keep-alive reuse, opened ${accepted.get()} sockets" }

        // Reply larger than 16 MiB succeeds.
        val big = send(pool, futures, 300L, "http://127.0.0.1:$port/big", timeoutKind = 1)
            .get(15, TimeUnit.SECONDS)
        check(big.ok && big.status == 200 && big.body.size == (16 shl 20) + 4096)

        pool.close()
        val deadline = System.nanoTime() + TimeUnit.SECONDS.toNanos(5)
        while (releases.get() == 0 && System.nanoTime() < deadline) Thread.sleep(10)
        check(releases.get() == 1) { "expected 1 release, got ${releases.get()}" }

        stop.set(true)
        server.close()
        acceptThread.join(2000)
    }

    private fun verifyNoRedirectAndWriteAtMostOnce() {
        val stop = AtomicBoolean(false)
        val bHits = AtomicInteger(0)
        val serverB = ServerSocket(0, 16, loopback)
        val portB = serverB.localPort
        val bThread = thread(isDaemon = true) {
            while (!stop.get()) {
                val s = try { serverB.accept() } catch (_: Throwable) { break }
                bHits.incrementAndGet()
                s.use {
                    readRequest(BufferedInputStream(it.getInputStream()))
                    it.getOutputStream().write("HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok".toByteArray())
                }
            }
        }

        val writeHits = ConcurrentHashMap<String, AtomicInteger>()
        val serverA = ServerSocket(0, 32, loopback)
        val portA = serverA.localPort
        val aThread = thread(isDaemon = true) {
            while (!stop.get()) {
                val sock = try { serverA.accept() } catch (_: Throwable) { break }
                thread(isDaemon = true) {
                    sock.use { s ->
                        val input = BufferedInputStream(s.getInputStream())
                        val out = s.getOutputStream()
                        while (true) {
                            val req = readRequest(input) ?: break
                            when {
                                req.path == "/redirect" -> {
                                    out.write(
                                        "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:$portB/final\r\nContent-Length: 0\r\n\r\n".toByteArray(),
                                    )
                                    out.flush()
                                }
                                req.path == "/warm" -> {
                                    out.write("HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nwarm".toByteArray())
                                    out.flush()
                                }
                                req.path.startsWith("/drop/") -> {
                                    writeHits.computeIfAbsent(req.path) { AtomicInteger(0) }.incrementAndGet()
                                    break // Close reused keep-alive connection without replying!
                                }
                            }
                        }
                    }
                }
            }
        }

        val (pool, futures, _) = makePool()

        // 1. Redirect is returned as 302 and NOT followed.
        val redir = send(pool, futures, 1L, "http://127.0.0.1:$portA/redirect").get(5, TimeUnit.SECONDS)
        check(redir.ok && redir.status == 302) { "expected 302, got $redir" }
        check(bHits.get() == 0) { "platform client followed redirect to server B!" }

        // 2. Writes over a reused keep-alive connection closed by the server are never retried.
        val cases = listOf(
            "POST" to "payload".toByteArray(),
            "POST" to ByteArray(0),
            "PUT" to "payload".toByteArray(),
            "PUT" to ByteArray(0),
            "DELETE" to ByteArray(0),
        )
        cases.forEachIndexed { idx, (method, body) ->
            val warm = send(pool, futures, 100L + idx * 2, "http://127.0.0.1:$portA/warm").get(5, TimeUnit.SECONDS)
            check(warm.ok && warm.status == 200)
            val path = "/drop/$idx-$method"
            val r = send(
                pool,
                futures,
                101L + idx * 2,
                "http://127.0.0.1:$portA$path",
                method = method,
                body = body,
                writes = true,
            ).get(5, TimeUnit.SECONDS)
            check(!r.ok) { "expected failure on closed connection for $path, got $r" }
            val count = writeHits[path]?.get() ?: 0
            check(count == 1) { "write $path hit server $count times (expected 1)" }
        }

        pool.close()
        stop.set(true)
        serverA.close()
        serverB.close()
        aThread.join(2000)
        bThread.join(2000)
    }

    private fun verifyTimeouts() {
        val stop = AtomicBoolean(false)
        val server = ServerSocket(0, 16, loopback)
        val port = server.localPort
        val acceptThread = thread(isDaemon = true) {
            while (!stop.get()) {
                val sock = try { server.accept() } catch (_: Throwable) { break }
                thread(isDaemon = true) {
                    sock.use { s ->
                        val req = readRequest(BufferedInputStream(s.getInputStream())) ?: return@thread
                        val out = s.getOutputStream()
                        when (req.path) {
                            "/silent" -> {
                                Thread.sleep(700)
                                runCatching {
                                    out.write("HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\nlate".toByteArray())
                                    out.flush()
                                }
                            }
                            "/trickle" -> {
                                runCatching {
                                    out.write("HTTP/1.1 200 OK\r\nContent-Length: 20\r\nConnection: close\r\n\r\n".toByteArray())
                                    out.flush()
                                    repeat(5) {
                                        Thread.sleep(150)
                                        out.write("abcd".toByteArray())
                                        out.flush()
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        val (pool, futures, _) = makePool(idleMs = 400L)

        // 1. Default Idle (400 ms) ends a 700 ms silent server.
        val silentIdle = send(pool, futures, 1L, "http://127.0.0.1:$port/silent", timeoutKind = 0)
            .get(5, TimeUnit.SECONDS)
        check(!silentIdle.ok) { "idle timeout did not fail silent server" }

        // 2. Default Idle (400 ms) allows a 750 ms trickling transfer (150 ms chunks).
        val trickleIdle = send(pool, futures, 2L, "http://127.0.0.1:$port/trickle", timeoutKind = 0)
            .get(5, TimeUnit.SECONDS)
        check(trickleIdle.ok && trickleIdle.body.size == 20) { "idle timeout killed active trickle" }

        // 3. Explicit LimitMs (350 ms) ends the active trickling transfer.
        val trickleLimit = send(pool, futures, 3L, "http://127.0.0.1:$port/trickle", timeoutKind = 2, timeoutMs = 350L)
            .get(5, TimeUnit.SECONDS)
        check(!trickleLimit.ok) { "total timeout did not end trickling transfer" }

        // 4. Timeout None survives the 700 ms silent server past 400 ms idle default.
        val silentNone = send(pool, futures, 4L, "http://127.0.0.1:$port/silent", timeoutKind = 1)
            .get(5, TimeUnit.SECONDS)
        check(silentNone.ok && silentNone.body.toString(StandardCharsets.UTF_8) == "late") {
            "no-timeout request failed: $silentNone"
        }

        pool.close()
        stop.set(true)
        server.close()
        acceptThread.join(2000)
    }
}
