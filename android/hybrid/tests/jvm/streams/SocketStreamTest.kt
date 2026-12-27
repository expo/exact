package exact.android

import java.io.DataInputStream
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.net.SocketAddress
import java.nio.ByteBuffer
import java.security.MessageDigest
import java.util.Base64
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import javax.net.ssl.SSLContext

private const val TEXT = 0x81
private const val BINARY = 0x82
private const val CLOSE = 0x88
private const val PING = 0x89
private const val PONG = 0x8a

/** Gives `pair.test` two addresses, of which only the second has a server. */
internal object Dial {
    @Volatile var before = {}
    @Volatile var dialed = false
    @Volatile var closed = CountDownLatch(1)

    fun addresses(name: String): Array<InetAddress> =
        if (name == "pair.test") arrayOf("::1", "127.0.0.1").map(InetAddress::getByName).toTypedArray() else InetAddress.getAllByName(name)

    /** The socket for the second address. */
    fun again(): Socket {
        dialed = false
        closed = CountDownLatch(1)
        before()
        return object : Socket() {
            override fun connect(endpoint: SocketAddress?, timeout: Int) {
                dialed = true
                super.connect(endpoint, timeout)
            }

            override fun close() {
                super.close()
                closed.countDown()
            }
        }
    }
}

/** The server's end of a WebSocket. */
private class Peer(val socket: Socket, accept: String? = null, more: String = "") {
    private val input = DataInputStream(socket.getInputStream())
    val head = socket.head()

    init {
        val key = head.lines().first { it.startsWith("Sec-WebSocket-Key: ") }.substringAfter(": ").trim()
        check(Base64.getDecoder().decode(key).size == 16)
        val digest = MessageDigest.getInstance("SHA-1").digest("${key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11".toByteArray())
        val proof = accept ?: Base64.getEncoder().encodeToString(digest)
        socket.say("HTTP/1.1 101 Switching Protocols\r\nUpgrade: WebSocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: $proof\r\n$more\r\n")
    }

    fun put(kind: Int, body: ByteArray) {
        val size = ByteBuffer.allocate(10).put(kind.toByte())
        if (body.size < 126) size.put(body.size.toByte()) else size.put(127).putLong(body.size.toLong())
        socket.getOutputStream().write(size.array().copyOf(size.position()) + body)
    }

    fun put(kind: Int, body: String) = put(kind, body.toByteArray())

    fun take(kind: Int): ByteArray {
        val got = input.readUnsignedByte()
        check(got == kind) { "got frame ${got.toString(16)}, not ${kind.toString(16)}" }
        val size = input.readUnsignedByte()
        check(size and 0x80 != 0) { "a client must mask its frames" }
        val length = when (size and 0x7f) {
            126 -> input.readUnsignedShort()
            127 -> input.readLong().toInt()
            else -> size and 0x7f
        }
        val mask = ByteArray(4).also(input::readFully)
        val body = ByteArray(length).also(input::readFully)
        return ByteArray(length) { (body[it].toInt() xor mask[it and 3].toInt()).toByte() }
    }

    fun closes(code: Int) = take(CLOSE).let { check(ByteBuffer.wrap(it).short.toInt() == code) { "closed with ${it.toList()}" } }
}

private fun ServerSocket.address(host: String = "127.0.0.1", scheme: String = "ws") = "$scheme://$host:$localPort/room?of=1"

private fun ServerSocket.peer(host: Host, idle: Int = 60_000, use: (Peer) -> Unit) {
    host.start(address(), idle)
    accept().use {
        it.soTimeout = 3_000
        val peer = Peer(it)
        host.expect(OPEN, 101)
        use(peer)
    }
}

/** Serves TLS with the certificate that the test's trust store holds, which names only `localhost`. */
private fun secure(use: (ServerSocket) -> Unit) = SSLContext.getDefault().serverSocketFactory.createServerSocket(0).use {
    it.soTimeout = 3_000
    use(it)
}

internal val socketCases = mapOf<String, (Host) -> Unit>(
    "a socket echoes text, answers a ping and hears the end" to { host ->
        serving { server ->
            server.peer(host) { peer ->
                for (line in listOf("GET /room?of=1 HTTP/1.1", "Host: 127.0.0.1:${server.localPort}", "X-Token: a b", "Sec-WebSocket-Version: 13")) {
                    check("$line\r\n" in peer.head) { "$line is missing: ${peer.head}" }
                }
                for (text in listOf("héllo", "x".repeat(300), "y".repeat(65_536))) {
                    host.send(text)
                    host.expect(SENT, 1)
                    val got = peer.take(TEXT)
                    check(String(got) == text)
                    peer.put(TEXT, got)
                    check(host.expect(MESSAGE) == text)
                }
                peer.put(0x01, "in ")
                peer.put(PING, "beat")
                peer.put(0x80, "parts")
                check(String(peer.take(PONG)) == "beat")
                check(host.expect(MESSAGE) == "in parts")
                peer.put(CLOSE, byteArrayOf(3, 0xe8.toByte()))
                host.expect(CLOSED)
                peer.closes(1000)
                peer.socket.isLeft()
            }
            host.silent()
        }
    },
    "a lost socket fails with its code" to { host ->
        serving { server ->
            server.peer(host) { it.put(CLOSE, byteArrayOf(0x0f, 0xa1.toByte())) }
            check(host.expect(FAILED) == "WebSocket closed: 4001")
            server.peer(host) {}
            check(host.expect(FAILED) == "WebSocket closed: 1006")
            host.silent()
        }
    },
    "a stopped socket closes with 1000 and says nothing more" to { host ->
        serving { server ->
            server.peer(host) { peer ->
                host.stop()
                peer.closes(1000)
                runCatching { peer.put(TEXT, "late") }
                peer.socket.isLeft()
                host.silent()
            }
        }
    },
    "the engine takes one message at a time" to { host ->
        host.reads = false
        serving { server ->
            server.peer(host) { peer ->
                peer.put(TEXT, "a")
                peer.put(TEXT, "b")
                check(host.expect(MESSAGE) == "a")
                host.next(200).let { check(it == null) { "$it came before the engine took the last" } }
                host.take()
                check(host.expect(MESSAGE) == "b")
            }
        }
    },
    "only the echo of a ping keeps a quiet socket open" to { host ->
        serving { server ->
            server.peer(host, 800) { peer ->
                repeat(3) { peer.put(PONG, peer.take(PING)) }
                host.next(1).let { check(it == null) { "got $it from a server that answers" } }
                peer.take(PING)
                peer.put(PONG, "another")
                host.expect(IDLE)
                peer.closes(1000)
            }
            host.silent()
        }
    },
    "a server that proves nothing or takes no subprotocol is no WebSocket" to { host ->
        serving { server ->
            host.start(server.address(), 60_000)
            server.accept().use { Peer(it, accept = "AAAA"); check("handshake" in host.expect(FAILED)) }
            for ((answer, takes) in listOf("" to false, "Sec-WebSocket-Protocol: chat\r\n" to true)) {
                host.start(server.address(), 60_000, "Sec-WebSocket-Protocol", "chat")
                server.accept().use {
                    Peer(it, more = answer)
                    if (takes) host.expect(OPEN, 101) else check("subprotocol" in host.expect(FAILED))
                }
            }
            host.expect(FAILED)
            host.start(server.address(), 60_000)
            server.accept().use {
                it.head()
                it.say("HTTP/1.1 302 Found\r\nLocation: /other\r\n\r\n")
                check("302" in host.expect(FAILED))
            }
        }
    },
    "a message that no other connection can repair is refused" to { host ->
        serving { server ->
            server.peer(host) { peer ->
                peer.put(BINARY, "b")
                check(host.expect(REFUSED) == "Binary WebSocket message")
                peer.closes(1003)
            }
            server.peer(host) { peer ->
                peer.put(TEXT, ByteArray(65_537))
                check(host.expect(REFUSED) == "Event exceeds 64 KiB")
                peer.closes(1009)
            }
        }
    },
    "a socket tries each address of its host until it is stopped" to { host ->
        serving { server ->
            host.start(server.address("pair.test"), 60_000)
            server.accept().use {
                Peer(it)
                host.expect(OPEN, 101)
            }
            host.expect(FAILED)
        }
        val gone = ServerSocket(0).use { it.address("pair.test") }
        val stopped = CountDownLatch(1)
        Dial.before = { host.stop(); stopped.countDown() }
        try {
            host.start(gone, 60_000)
            check(stopped.await(3, TimeUnit.SECONDS) && Dial.closed.await(3, TimeUnit.SECONDS))
        } finally {
            Dial.before = {}
        }
        check(!Dial.dialed) { "it dialed after its end" }
        host.silent()
    },
    "a socket that waits to open sets no timer for a ping" to { host ->
        host.start("ws://127.0.0.1:1/", 1_000, wait = 60_000)
        check(host.remaining() > 1_000) { "it wakes in ${host.remaining()} ms" }
        host.stop()
    },
    "a cleartext socket needs the permission of the app" to { host ->
        host.start("ws://secure.test/", 60_000)
        check("not permitted" in host.expect(FAILED))
    },
    "a certificate must name the host" to { host ->
        secure { server ->
            host.start(server.address("localhost", "wss"), 60_000)
            server.accept().use {
                val peer = Peer(it)
                host.expect(OPEN, 101)
                peer.put(TEXT, "safe")
                check(host.expect(MESSAGE) == "safe")
                host.stop()
                peer.closes(1000)
            }
            host.start(server.address(scheme = "wss"), 60_000)
            server.accept().use { runCatching { Peer(it) } }
            host.expect(FAILED)
        }
    },
)
