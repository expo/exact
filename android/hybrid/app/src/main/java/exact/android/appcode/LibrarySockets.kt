package exact.android

import android.content.Context
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.net.InetSocketAddress
import java.net.URI
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.channels.SelectionKey
import java.nio.channels.Selector
import java.nio.channels.SocketChannel
import java.nio.charset.StandardCharsets
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.Base64
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.ConcurrentLinkedQueue
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import javax.net.ssl.SNIHostName
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLEngine
import javax.net.ssl.SSLEngineResult

internal const val LIBRARY_SOCKETS = true

internal object LibrarySocketsNative {
    @JvmStatic
    external fun install(handle: Long, factory: LibrarySocketsFactory)

    @JvmStatic
    external fun onEvent(
        poolCtx: Long,
        id: Long,
        kind: Int,
        argLong: Long,
        argInt: Int,
        data1: ByteArray?,
        data2: ByteArray?,
    )

    @JvmStatic
    external fun release(poolCtx: Long)
}

internal fun installLibrarySockets(handle: Long, context: Context) {
    LibrarySocketsNative.install(handle, LibrarySocketsFactory())
}

internal typealias LibrarySocketsEvent =
    (poolCtx: Long, id: Long, kind: Int, argLong: Long, argInt: Int, data1: ByteArray?, data2: ByteArray?) -> Unit

internal typealias LibrarySocketsRelease = (poolCtx: Long) -> Unit

internal interface LibrarySocketsPool {
    fun connect(id: Long, spec: ByteBuffer)
    fun send(id: Long, seq: Long, kind: Int, payload: ByteBuffer)
    fun read(id: Long, credits: Int)
    fun closeSocket(id: Long, code: Int, reason: String)
    fun dropSocket(id: Long)
    fun close()
}

internal open class LibrarySocketsFactory(
    private val onEvent: LibrarySocketsEvent = LibrarySocketsNative::onEvent,
    private val onRelease: LibrarySocketsRelease = LibrarySocketsNative::release,
) {
    open fun open(poolCtx: Long): LibrarySocketsPool =
        NioLibrarySocketsPool(poolCtx, onEvent, onRelease)
}

/**
 * Single-thread Java NIO `Selector` + `SSLEngine` RFC 6455 WebSocket pool for one opened library
 * (LLP 1279 step 5b, P12).
 *
 * - One selector thread handles hundreds of simultaneous open WebSockets with zero extra deps.
 * - Uses system `SSLContext.getDefault()` with SNI and HTTPS hostname verification.
 * - Applies true TCP backpressure: clears `OP_READ` whenever `credits == 0` so the peer pauses
 *   without filling heap memory.
 */
internal class NioLibrarySocketsPool(
    private val poolCtx: Long,
    private val onEvent: LibrarySocketsEvent,
    private val onRelease: LibrarySocketsRelease,
    private val sslContextProvider: () -> SSLContext = { SSLContext.getDefault() },
) : LibrarySocketsPool {
    companion object {
        private const val EV_OPENED = 1
        private const val EV_MESSAGE = 2
        private const val EV_SENT = 3
        private const val EV_CLOSED = 4
        private const val EV_FAILED = 5

        private const val WS_TEXT = 1
        private const val WS_BINARY = 2
        private const val WS_PING = 3
        private const val WS_PONG = 4

        private const val OP_CONT = 0x0
        private const val OP_TEXT = 0x1
        private const val OP_BINARY = 0x2
        private const val OP_CLOSE = 0x8
        private const val OP_PING = 0x9
        private const val OP_PONG = 0xA

        private const val WS_GUID = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
        private const val MAX_HANDSHAKE_BYTES = 64 * 1024
    }

    private sealed class Cmd {
        class Connect(
            val id: Long,
            val url: String,
            val headers: List<Pair<String, String>>,
            val protocols: List<String>,
        ) : Cmd()
        class Send(val id: Long, val seq: Long, val kind: Int, val payload: ByteArray) : Cmd()
        class Read(val id: Long, val credits: Int) : Cmd()
        class Close(val id: Long, val code: Int, val reason: String) : Cmd()
        class Drop(val id: Long) : Cmd()
        object Shutdown : Cmd()
    }

    private class PendingWrite(val bytes: ByteBuffer, val seq: Long)

    private class Conn(
        val id: Long,
        val uri: URI,
        val headers: List<Pair<String, String>>,
        val protocols: List<String>,
        val channel: SocketChannel,
        val key: SelectionKey,
        val tls: SSLEngine?,
        val clientKey: String,
    ) {
        var tcpConnected = false
        var tlsHandshaked = (tls == null)
        var wsOpened = false
        var closeSent = false
        var terminated = false
        var credits = 0

        // TLS buffers (allocated lazily only for wss://).
        var netIn: ByteBuffer? = tls?.let { ByteBuffer.allocate(maxOf(it.session.packetBufferSize, 32 * 1024)) }
        var netOut: ByteBuffer? = tls?.let { ByteBuffer.allocate(maxOf(it.session.packetBufferSize, 32 * 1024)) }
        var appIn: ByteBuffer? = tls?.let { ByteBuffer.allocate(maxOf(it.session.applicationBufferSize, 32 * 1024)) }

        // Decrypted/plaintext receive buffer + RFC 6455 parser state.
        var recvBuf = ByteArray(16 * 1024)
        var recvStart = 0
        var recvEnd = 0
        var fragOpcode = -1
        var fragOut = ByteArrayOutputStream()

        // Outbound plaintext queue (handshake + masked frames) and raw socket write queue.
        val appWrites = ArrayDeque<PendingWrite>()
        val rawWrites = ArrayDeque<PendingWrite>()
    }

    private val selector: Selector = Selector.open()
    private val commands = ConcurrentLinkedQueue<Cmd>()
    private val closed = AtomicBoolean(false)
    private val conns = HashMap<Long, Conn>()
    private val rng = SecureRandom()
    private val plainReadBuf = ByteBuffer.allocate(64 * 1024)
    private val worker: Thread

    init {
        worker = Thread({ runLoop() }, "ExactLibSockets").apply {
            isDaemon = true
            start()
        }
    }

    override fun connect(id: Long, spec: ByteBuffer) {
        if (closed.get()) return
        val parsed = decodeSpec(spec)
        if (parsed == null) {
            emitFailed(id, "malformed WebSocket connect spec")
            return
        }
        commands.offer(Cmd.Connect(id, parsed.first, parsed.second, parsed.third))
        selector.wakeup()
    }

    override fun send(id: Long, seq: Long, kind: Int, payload: ByteBuffer) {
        if (closed.get()) {
            emitSent(id, seq, false, "WebSocket pool is closed")
            return
        }
        val bytes = copyByteBuffer(payload)
        commands.offer(Cmd.Send(id, seq, kind, bytes))
        selector.wakeup()
    }

    override fun read(id: Long, credits: Int) {
        if (closed.get() || credits <= 0) return
        commands.offer(Cmd.Read(id, credits))
        selector.wakeup()
    }

    override fun closeSocket(id: Long, code: Int, reason: String) {
        if (closed.get()) return
        commands.offer(Cmd.Close(id, code, reason))
        selector.wakeup()
    }

    override fun dropSocket(id: Long) {
        if (closed.get()) return
        commands.offer(Cmd.Drop(id))
        selector.wakeup()
    }

    override fun close() {
        if (!closed.compareAndSet(false, true)) return
        commands.offer(Cmd.Shutdown)
        selector.wakeup()
    }

    private fun runLoop() {
        try {
            while (true) {
                if (drainCommands()) break
                selector.select(50L)
                val iter = selector.selectedKeys().iterator()
                while (iter.hasNext()) {
                    val key = iter.next()
                    iter.remove()
                    if (!key.isValid) continue
                    val conn = key.attachment() as? Conn ?: continue
                    try {
                        if (key.isConnectable) handleConnect(conn)
                        if (key.isValid && key.isWritable) handleWrite(conn)
                        if (key.isValid && key.isReadable) handleRead(conn)
                    } catch (t: Throwable) {
                        failConn(conn, t.message ?: t.javaClass.simpleName)
                    }
                }
            }
        } catch (_: Throwable) {
        } finally {
            for (c in conns.values.toList()) {
                closeChannelQuietly(c)
            }
            conns.clear()
            runCatching { selector.close() }
            onRelease(poolCtx)
        }
    }

    private fun drainCommands(): Boolean {
        while (true) {
            val cmd = commands.poll() ?: return false
            when (cmd) {
                is Cmd.Shutdown -> return true
                is Cmd.Connect -> startConnect(cmd)
                is Cmd.Send -> handleSendCmd(cmd)
                is Cmd.Read -> handleReadCmd(cmd)
                is Cmd.Close -> handleCloseCmd(cmd)
                is Cmd.Drop -> {
                    conns.remove(cmd.id)?.let { c ->
                        c.terminated = true
                        closeChannelQuietly(c)
                    }
                }
            }
        }
    }

    private fun startConnect(cmd: Cmd.Connect) {
        try {
            val uri = URI(cmd.url)
            val scheme = uri.scheme?.lowercase() ?: throw IOException("missing scheme")
            val isTls = when (scheme) {
                "wss" -> true
                "ws" -> false
                else -> throw IOException("unsupported WebSocket scheme: $scheme")
            }
            val host = uri.host ?: throw IOException("missing host")
            val port = if (uri.port > 0) uri.port else if (isTls) 443 else 80
            val channel = SocketChannel.open()
            channel.configureBlocking(false)
            runCatching { channel.socket().tcpNoDelay = true }
            val connectedNow = channel.connect(InetSocketAddress(host, port))

            val tls = if (isTls) {
                val engine = sslContextProvider().createSSLEngine(host, port)
                engine.useClientMode = true
                val params = engine.sslParameters
                params.endpointIdentificationAlgorithm = "HTTPS"
                if (!host.contains(':') && !host.all { it.isDigit() || it == '.' }) {
                    params.serverNames = listOf(SNIHostName(host))
                }
                engine.sslParameters = params
                engine
            } else {
                null
            }

            val entropy = ByteArray(16)
            rng.nextBytes(entropy)
            val clientKey = Base64.getEncoder().encodeToString(entropy)
            val ops = if (connectedNow) SelectionKey.OP_READ or SelectionKey.OP_WRITE else SelectionKey.OP_CONNECT
            val key = channel.register(selector, ops)
            val conn = Conn(cmd.id, uri, cmd.headers, cmd.protocols, channel, key, tls, clientKey)
            key.attach(conn)
            conns[cmd.id] = conn
            if (connectedNow) {
                onTcpConnected(conn)
            }
        } catch (t: Throwable) {
            emitFailed(cmd.id, t.message ?: t.javaClass.simpleName)
        }
    }

    private fun handleConnect(conn: Conn) {
        if (conn.channel.finishConnect()) {
            onTcpConnected(conn)
        }
    }

    private fun onTcpConnected(conn: Conn) {
        conn.tcpConnected = true
        if (conn.tls != null) {
            conn.tls.beginHandshake()
            stepTlsHandshake(conn)
        } else {
            queueHandshakeRequest(conn)
        }
        updateInterestOps(conn)
    }

    private fun queueHandshakeRequest(conn: Conn) {
        val host = conn.uri.host
        val isTls = conn.uri.scheme.equals("wss", ignoreCase = true)
        val defaultPort = if (isTls) 443 else 80
        val port = if (conn.uri.port > 0) conn.uri.port else defaultPort
        val hostHeader = if (port == defaultPort) host else "$host:$port"
        val rawPath = conn.uri.rawPath?.takeIf { it.isNotEmpty() } ?: "/"
        val target = conn.uri.rawQuery?.let { "$rawPath?$it" } ?: rawPath

        val sb = StringBuilder()
        sb.append("GET ").append(target).append(" HTTP/1.1\r\n")
        sb.append("Host: ").append(hostHeader).append("\r\n")
        sb.append("Upgrade: websocket\r\n")
        sb.append("Connection: Upgrade\r\n")
        sb.append("Sec-WebSocket-Key: ").append(conn.clientKey).append("\r\n")
        sb.append("Sec-WebSocket-Version: 13\r\n")
        if (conn.protocols.isNotEmpty()) {
            sb.append("Sec-WebSocket-Protocol: ").append(conn.protocols.joinToString(", ")).append("\r\n")
        }
        for ((k, v) in conn.headers) {
            sb.append(k).append(": ").append(v).append("\r\n")
        }
        sb.append("\r\n")
        queuePlainWrite(conn, sb.toString().toByteArray(StandardCharsets.ISO_8859_1), 0L)
    }

    private fun handleSendCmd(cmd: Cmd.Send) {
        val conn = conns[cmd.id]
        if (conn == null || conn.terminated || conn.closeSent) {
            emitSent(cmd.id, cmd.seq, false, "WebSocket is closed")
            return
        }
        val opcode = when (cmd.kind) {
            WS_TEXT -> OP_TEXT
            WS_BINARY -> OP_BINARY
            WS_PING -> OP_PING
            WS_PONG -> OP_PONG
            else -> {
                emitSent(cmd.id, cmd.seq, false, "unsupported WebSocket frame kind ${cmd.kind}")
                return
            }
        }
        val frame = encodeClientFrame(opcode, cmd.payload)
        queuePlainWrite(conn, frame, cmd.seq)
        handleWrite(conn)
        if (!conn.terminated) updateInterestOps(conn)
    }

    private fun handleReadCmd(cmd: Cmd.Read) {
        val conn = conns[cmd.id] ?: return
        if (conn.terminated) return
        conn.credits += cmd.credits
        if (conn.wsOpened) {
            drainDecodedFrames(conn)
        }
        if (!conn.terminated) updateInterestOps(conn)
    }

    private fun handleCloseCmd(cmd: Cmd.Close) {
        val conn = conns[cmd.id] ?: return
        if (conn.terminated) return
        if (!conn.wsOpened) {
            conn.terminated = true
            conns.remove(conn.id)
            closeChannelQuietly(conn)
            emitClosed(conn.id, cmd.code, cmd.reason, true)
            return
        }
        if (!conn.closeSent) {
            conn.closeSent = true
            val reasonBytes = cmd.reason.toByteArray(StandardCharsets.UTF_8)
            val payload = ByteArray(2 + reasonBytes.size)
            payload[0] = ((cmd.code ushr 8) and 0xFF).toByte()
            payload[1] = (cmd.code and 0xFF).toByte()
            System.arraycopy(reasonBytes, 0, payload, 2, reasonBytes.size)
            queuePlainWrite(conn, encodeClientFrame(OP_CLOSE, payload), 0L)
            handleWrite(conn)
        }
        if (!conn.terminated) {
            conn.terminated = true
            conns.remove(conn.id)
            closeChannelQuietly(conn)
            emitClosed(conn.id, cmd.code, cmd.reason, true)
        }
    }

    private fun queuePlainWrite(conn: Conn, bytes: ByteArray, seq: Long) {
        if (conn.tls == null) {
            conn.rawWrites.addLast(PendingWrite(ByteBuffer.wrap(bytes), seq))
        } else {
            conn.appWrites.addLast(PendingWrite(ByteBuffer.wrap(bytes), seq))
        }
    }

    private fun handleWrite(conn: Conn) {
        if (conn.terminated || !conn.tcpConnected) return
        if (conn.tls != null && !conn.tlsHandshaked) {
            flushRawWrites(conn)
            if (!conn.terminated) stepTlsHandshake(conn)
            return
        }
        if (conn.tls != null) {
            wrapAppWrites(conn)
        }
        flushRawWrites(conn)
        if (!conn.terminated) updateInterestOps(conn)
    }

    private fun wrapAppWrites(conn: Conn) {
        val tls = conn.tls ?: return
        val netOut = conn.netOut ?: return
        while (conn.appWrites.isNotEmpty() && conn.rawWrites.size < 4) {
            val head = conn.appWrites.first()
            netOut.clear()
            val res = tls.wrap(head.bytes, netOut)
            when (res.status) {
                SSLEngineResult.Status.OK -> {
                    netOut.flip()
                    val finished = !head.bytes.hasRemaining()
                    val seq = if (finished) head.seq else 0L
                    if (netOut.hasRemaining()) {
                        val copy = ByteArray(netOut.remaining())
                        netOut.get(copy)
                        conn.rawWrites.addLast(PendingWrite(ByteBuffer.wrap(copy), seq))
                    } else if (finished && seq != 0L) {
                        emitSent(conn.id, seq, true, "")
                    }
                    if (finished) conn.appWrites.removeFirst()
                }
                SSLEngineResult.Status.BUFFER_OVERFLOW -> {
                    val larger = ByteBuffer.allocate(maxOf(netOut.capacity() * 2, tls.session.packetBufferSize))
                    conn.netOut = larger
                }
                SSLEngineResult.Status.CLOSED -> {
                    failConn(conn, "TLS connection closed during send")
                    return
                }
                else -> break
            }
        }
    }

    private fun flushRawWrites(conn: Conn) {
        while (conn.rawWrites.isNotEmpty()) {
            val head = conn.rawWrites.first()
            val n = conn.channel.write(head.bytes)
            if (n < 0) throw IOException("socket closed during write")
            if (head.bytes.hasRemaining()) return
            conn.rawWrites.removeFirst()
            if (head.seq != 0L) {
                emitSent(conn.id, head.seq, true, "")
            }
        }
    }

    private fun handleRead(conn: Conn) {
        if (conn.terminated || !conn.tcpConnected) return
        if (conn.tls != null) {
            val netIn = conn.netIn!!
            val n = conn.channel.read(netIn)
            if (n < 0) {
                handlePeerEof(conn)
                return
            }
            if (!conn.tlsHandshaked) {
                stepTlsHandshake(conn)
            }
            if (conn.tlsHandshaked && !conn.terminated) {
                unwrapTlsData(conn)
            }
        } else {
            plainReadBuf.clear()
            val n = conn.channel.read(plainReadBuf)
            if (n < 0) {
                handlePeerEof(conn)
                return
            }
            if (n > 0) {
                plainReadBuf.flip()
                appendRecv(conn, plainReadBuf.array(), 0, n)
            }
        }
        if (!conn.terminated) {
            if (!conn.wsOpened) {
                tryParseHandshake(conn)
            }
            if (conn.wsOpened && !conn.terminated) {
                drainDecodedFrames(conn)
            }
            if (!conn.terminated) updateInterestOps(conn)
        }
    }

    private fun stepTlsHandshake(conn: Conn) {
        val tls = conn.tls ?: return
        val netIn = conn.netIn!!
        val netOut = conn.netOut!!
        val appIn = conn.appIn!!
        while (!conn.terminated) {
            when (tls.handshakeStatus) {
                SSLEngineResult.HandshakeStatus.FINISHED,
                SSLEngineResult.HandshakeStatus.NOT_HANDSHAKING -> {
                    conn.tlsHandshaked = true
                    queueHandshakeRequest(conn)
                    wrapAppWrites(conn)
                    flushRawWrites(conn)
                    if (netIn.position() > 0) unwrapTlsData(conn)
                    return
                }
                SSLEngineResult.HandshakeStatus.NEED_TASK -> {
                    while (true) {
                        val task = tls.delegatedTask ?: break
                        task.run()
                    }
                }
                SSLEngineResult.HandshakeStatus.NEED_WRAP -> {
                    netOut.clear()
                    val res = tls.wrap(ByteBuffer.allocate(0), netOut)
                    if (res.status == SSLEngineResult.Status.BUFFER_OVERFLOW) {
                        conn.netOut = ByteBuffer.allocate(maxOf(netOut.capacity() * 2, tls.session.packetBufferSize))
                        continue
                    }
                    netOut.flip()
                    if (netOut.hasRemaining()) {
                        val copy = ByteArray(netOut.remaining())
                        netOut.get(copy)
                        conn.rawWrites.addLast(PendingWrite(ByteBuffer.wrap(copy), 0L))
                        flushRawWrites(conn)
                    }
                    if (res.status == SSLEngineResult.Status.CLOSED) {
                        failConn(conn, "TLS handshake closed")
                        return
                    }
                }
                SSLEngineResult.HandshakeStatus.NEED_UNWRAP -> {
                    netIn.flip()
                    appIn.clear()
                    val res = tls.unwrap(netIn, appIn)
                    netIn.compact()
                    when (res.status) {
                        SSLEngineResult.Status.OK -> {
                            appIn.flip()
                            if (appIn.hasRemaining()) {
                                val bytes = ByteArray(appIn.remaining())
                                appIn.get(bytes)
                                appendRecv(conn, bytes, 0, bytes.size)
                            }
                        }
                        SSLEngineResult.Status.BUFFER_UNDERFLOW -> {
                            if (netIn.capacity() < tls.session.packetBufferSize) {
                                val bigger = ByteBuffer.allocate(tls.session.packetBufferSize)
                                netIn.flip()
                                bigger.put(netIn)
                                conn.netIn = bigger
                            }
                            return
                        }
                        SSLEngineResult.Status.BUFFER_OVERFLOW -> {
                            conn.appIn = ByteBuffer.allocate(maxOf(appIn.capacity() * 2, tls.session.applicationBufferSize))
                        }
                        SSLEngineResult.Status.CLOSED -> {
                            failConn(conn, "TLS handshake closed by peer")
                            return
                        }
                    }
                }
            }
        }
    }

    private fun unwrapTlsData(conn: Conn) {
        val tls = conn.tls ?: return
        val netIn = conn.netIn!!
        while (!conn.terminated) {
            netIn.flip()
            if (!netIn.hasRemaining()) {
                netIn.compact()
                return
            }
            val appIn = conn.appIn!!
            appIn.clear()
            val res = tls.unwrap(netIn, appIn)
            netIn.compact()
            when (res.status) {
                SSLEngineResult.Status.OK -> {
                    appIn.flip()
                    if (appIn.hasRemaining()) {
                        val bytes = ByteArray(appIn.remaining())
                        appIn.get(bytes)
                        appendRecv(conn, bytes, 0, bytes.size)
                    }
                    if (res.handshakeStatus == SSLEngineResult.HandshakeStatus.NEED_TASK) {
                        while (true) {
                            val task = tls.delegatedTask ?: break
                            task.run()
                        }
                    }
                }
                SSLEngineResult.Status.BUFFER_UNDERFLOW -> return
                SSLEngineResult.Status.BUFFER_OVERFLOW -> {
                    conn.appIn = ByteBuffer.allocate(maxOf(appIn.capacity() * 2, tls.session.applicationBufferSize))
                }
                SSLEngineResult.Status.CLOSED -> {
                    handlePeerEof(conn)
                    return
                }
            }
        }
    }

    private fun appendRecv(conn: Conn, data: ByteArray, offset: Int, len: Int) {
        if (len <= 0) return
        if (conn.recvStart == conn.recvEnd) {
            conn.recvStart = 0
            conn.recvEnd = 0
        } else if (conn.recvStart > 32 * 1024) {
            val live = conn.recvEnd - conn.recvStart
            System.arraycopy(conn.recvBuf, conn.recvStart, conn.recvBuf, 0, live)
            conn.recvStart = 0
            conn.recvEnd = live
        }
        val need = conn.recvEnd + len
        if (need > conn.recvBuf.size) {
            val live = conn.recvEnd - conn.recvStart
            var newCap = conn.recvBuf.size * 2
            while (newCap < live + len) newCap *= 2
            val next = ByteArray(newCap)
            System.arraycopy(conn.recvBuf, conn.recvStart, next, 0, live)
            conn.recvBuf = next
            conn.recvStart = 0
            conn.recvEnd = live
        }
        System.arraycopy(data, offset, conn.recvBuf, conn.recvEnd, len)
        conn.recvEnd += len
    }

    private fun tryParseHandshake(conn: Conn) {
        val len = conn.recvEnd - conn.recvStart
        var headerEnd = -1
        for (i in conn.recvStart until conn.recvEnd - 3) {
            if (conn.recvBuf[i] == '\r'.code.toByte() &&
                conn.recvBuf[i + 1] == '\n'.code.toByte() &&
                conn.recvBuf[i + 2] == '\r'.code.toByte() &&
                conn.recvBuf[i + 3] == '\n'.code.toByte()
            ) {
                headerEnd = i
                break
            }
        }
        if (headerEnd < 0) {
            if (len > MAX_HANDSHAKE_BYTES) {
                failConn(conn, "WebSocket handshake response exceeds 64 KiB")
            }
            return
        }
        val head = String(conn.recvBuf, conn.recvStart, headerEnd - conn.recvStart, StandardCharsets.UTF_8)
        conn.recvStart = headerEnd + 4
        val lines = head.split("\r\n")
        val statusParts = lines.firstOrNull()?.split(' ') ?: emptyList()
        if (statusParts.size < 2 || statusParts[1] != "101") {
            failConn(conn, "WebSocket handshake rejected with HTTP ${statusParts.getOrNull(1) ?: "?"}")
            return
        }
        var hasUpgrade = false
        var hasConn = false
        var gotAccept: String? = null
        var gotProto = ""
        val respHeaders = ArrayList<Pair<String, String>>()
        for (i in 1 until lines.size) {
            val line = lines[i]
            val colon = line.indexOf(':')
            if (colon <= 0) continue
            val k = line.substring(0, colon).trim()
            val v = line.substring(colon + 1).trim()
            respHeaders.add(k to v)
            when {
                k.equals("upgrade", ignoreCase = true) && v.equals("websocket", ignoreCase = true) ->
                    hasUpgrade = true
                k.equals("connection", ignoreCase = true) &&
                    v.split(',').any { it.trim().equals("upgrade", ignoreCase = true) } ->
                    hasConn = true
                k.equals("sec-websocket-accept", ignoreCase = true) -> gotAccept = v
                k.equals("sec-websocket-protocol", ignoreCase = true) -> gotProto = v
            }
        }
        val sha1 = MessageDigest.getInstance("SHA-1")
            .digest((conn.clientKey + WS_GUID).toByteArray(StandardCharsets.ISO_8859_1))
        val expectedAccept = Base64.getEncoder().encodeToString(sha1)
        if (!hasUpgrade || !hasConn || gotAccept != expectedAccept) {
            failConn(conn, "invalid WebSocket upgrade response")
            return
        }
        if (gotProto.isNotEmpty() && !conn.protocols.contains(gotProto)) {
            failConn(conn, "server selected unrequested subprotocol `$gotProto`")
            return
        }
        conn.wsOpened = true
        onEvent(
            poolCtx,
            conn.id,
            EV_OPENED,
            0L,
            0,
            gotProto.toByteArray(StandardCharsets.UTF_8),
            encodeWsHeaders(respHeaders),
        )
    }

    private fun drainDecodedFrames(conn: Conn) {
        while (!conn.terminated) {
            val avail = conn.recvEnd - conn.recvStart
            if (avail < 2) return
            val b0 = conn.recvBuf[conn.recvStart].toInt() and 0xFF
            val b1 = conn.recvBuf[conn.recvStart + 1].toInt() and 0xFF
            val fin = (b0 and 0x80) != 0
            val rsv = b0 and 0x70
            val opcode = b0 and 0x0F
            val masked = (b1 and 0x80) != 0
            if (rsv != 0 || masked) {
                failConn(conn, "WebSocket protocol error (rsv/mask)")
                return
            }
            val isControl = (opcode and 0x08) != 0
            // Gate data messages strictly on caller credits so slow readers hold TCP back!
            if (!isControl && conn.credits <= 0) return

            val len7 = b1 and 0x7F
            val headerLen: Int
            val payloadLen: Long
            when (len7) {
                in 0..125 -> {
                    headerLen = 2
                    payloadLen = len7.toLong()
                }
                126 -> {
                    if (avail < 4) return
                    headerLen = 4
                    payloadLen = (((conn.recvBuf[conn.recvStart + 2].toInt() and 0xFF) shl 8) or
                        (conn.recvBuf[conn.recvStart + 3].toInt() and 0xFF)).toLong()
                }
                else -> {
                    if (avail < 10) return
                    headerLen = 10
                    var v = 0L
                    for (i in 0 until 8) {
                        v = (v shl 8) or (conn.recvBuf[conn.recvStart + 2 + i].toLong() and 0xFFL)
                    }
                    if (v < 0L || v > Int.MAX_VALUE.toLong()) {
                        failConn(conn, "WebSocket frame length overflow")
                        return
                    }
                    payloadLen = v
                }
            }
            if (isControl && (!fin || payloadLen > 125L)) {
                failConn(conn, "invalid WebSocket control frame")
                return
            }
            val total = headerLen + payloadLen.toInt()
            if (avail < total) return

            val payload = ByteArray(payloadLen.toInt())
            if (payload.isNotEmpty()) {
                System.arraycopy(conn.recvBuf, conn.recvStart + headerLen, payload, 0, payload.size)
            }
            conn.recvStart += total

            when (opcode) {
                OP_PING -> {
                    queuePlainWrite(conn, encodeClientFrame(OP_PONG, payload), 0L)
                    handleWrite(conn)
                }
                OP_PONG -> {
                    if (conn.credits > 0) conn.credits -= 1
                    onEvent(poolCtx, conn.id, EV_MESSAGE, WS_PONG.toLong(), 0, payload, null)
                }
                OP_CLOSE -> {
                    val (code, reason) = decodeClosePayload(payload)
                    if (!conn.closeSent) {
                        conn.closeSent = true
                        queuePlainWrite(conn, encodeClientFrame(OP_CLOSE, payload), 0L)
                        runCatching { handleWrite(conn) }
                    }
                    conn.terminated = true
                    conns.remove(conn.id)
                    closeChannelQuietly(conn)
                    emitClosed(conn.id, code, reason, true)
                    return
                }
                OP_TEXT, OP_BINARY -> {
                    if (conn.fragOpcode != -1) {
                        failConn(conn, "unexpected data frame during fragment")
                        return
                    }
                    if (fin) {
                        conn.credits -= 1
                        val kind = if (opcode == OP_TEXT) WS_TEXT else WS_BINARY
                        onEvent(poolCtx, conn.id, EV_MESSAGE, kind.toLong(), 0, payload, null)
                    } else {
                        conn.fragOpcode = opcode
                        conn.fragOut.reset()
                        conn.fragOut.write(payload)
                    }
                }
                OP_CONT -> {
                    if (conn.fragOpcode == -1) {
                        failConn(conn, "unexpected continuation frame")
                        return
                    }
                    conn.fragOut.write(payload)
                    if (fin) {
                        val startOp = conn.fragOpcode
                        conn.fragOpcode = -1
                        val full = conn.fragOut.toByteArray()
                        conn.fragOut.reset()
                        conn.credits -= 1
                        val kind = if (startOp == OP_TEXT) WS_TEXT else WS_BINARY
                        onEvent(poolCtx, conn.id, EV_MESSAGE, kind.toLong(), 0, full, null)
                    }
                }
                else -> {
                    failConn(conn, "unsupported WebSocket opcode $opcode")
                    return
                }
            }
        }
    }

    private fun updateInterestOps(conn: Conn) {
        if (conn.terminated || !conn.key.isValid) return
        var ops = 0
        if (!conn.tcpConnected) {
            ops = SelectionKey.OP_CONNECT
        } else {
            val needWrite = conn.rawWrites.isNotEmpty() || conn.appWrites.isNotEmpty()
            if (needWrite) ops = ops or SelectionKey.OP_WRITE
            // Read during TLS/WS handshake, or whenever caller has granted credits (true TCP backpressure!).
            val wantRead = !conn.tlsHandshaked || !conn.wsOpened || conn.credits > 0
            if (wantRead) ops = ops or SelectionKey.OP_READ
        }
        conn.key.interestOps(ops)
    }

    private fun handlePeerEof(conn: Conn) {
        if (conn.terminated) return
        conn.terminated = true
        conns.remove(conn.id)
        closeChannelQuietly(conn)
        if (conn.wsOpened) {
            emitClosed(conn.id, 1006, "connection closed unexpectedly", false)
        } else {
            emitFailed(conn.id, "connection closed during handshake")
        }
    }

    private fun failConn(conn: Conn, message: String) {
        if (conn.terminated) return
        conn.terminated = true
        conns.remove(conn.id)
        closeChannelQuietly(conn)
        emitFailed(conn.id, message)
    }

    private fun closeChannelQuietly(conn: Conn) {
        runCatching { conn.key.cancel() }
        runCatching { conn.channel.close() }
    }

    private fun encodeClientFrame(opcode: Int, payload: ByteArray): ByteArray {
        val len = payload.size
        val hdrLen = when {
            len <= 125 -> 6
            len <= 65535 -> 8
            else -> 14
        }
        val out = ByteArray(hdrLen + len)
        out[0] = (0x80 or (opcode and 0x0F)).toByte()
        var pos = 2
        when {
            len <= 125 -> out[1] = (0x80 or len).toByte()
            len <= 65535 -> {
                out[1] = (0x80 or 126).toByte()
                out[2] = ((len ushr 8) and 0xFF).toByte()
                out[3] = (len and 0xFF).toByte()
                pos = 4
            }
            else -> {
                out[1] = (0x80 or 127).toByte()
                val l = len.toLong()
                for (i in 0 until 8) {
                    out[2 + i] = ((l ushr ((7 - i) * 8)) and 0xFFL).toByte()
                }
                pos = 10
            }
        }
        val mask = ByteArray(4)
        rng.nextBytes(mask)
        System.arraycopy(mask, 0, out, pos, 4)
        pos += 4
        for (i in 0 until len) {
            out[pos + i] = (payload[i].toInt() xor mask[i and 3].toInt()).toByte()
        }
        return out
    }

    private fun decodeClosePayload(payload: ByteArray): Pair<Int, String> {
        if (payload.isEmpty()) return 1005 to ""
        if (payload.size == 1) return 1002 to ""
        val code = ((payload[0].toInt() and 0xFF) shl 8) or (payload[1].toInt() and 0xFF)
        val reason = String(payload, 2, payload.size - 2, StandardCharsets.UTF_8)
        return code to reason
    }

    private fun emitSent(id: Long, seq: Long, ok: Boolean, reason: String) {
        onEvent(poolCtx, id, EV_SENT, seq, if (ok) 1 else 0, reason.toByteArray(StandardCharsets.UTF_8), null)
    }

    private fun emitClosed(id: Long, code: Int, reason: String, clean: Boolean) {
        onEvent(
            poolCtx,
            id,
            EV_CLOSED,
            if (clean) 1L else 0L,
            code,
            reason.toByteArray(StandardCharsets.UTF_8),
            null,
        )
    }

    private fun emitFailed(id: Long, message: String) {
        onEvent(poolCtx, id, EV_FAILED, 0L, 0, message.toByteArray(StandardCharsets.UTF_8), null)
    }

    private fun decodeSpec(buf: ByteBuffer): Triple<String, List<Pair<String, String>>, List<String>>? {
        val slice = buf.duplicate().order(ByteOrder.LITTLE_ENDIAN)
        fun readInt(): Int? = if (slice.remaining() >= 4) slice.int else null
        fun readStr(): String? {
            val len = readInt() ?: return null
            if (len < 0 || len > slice.remaining()) return null
            val b = ByteArray(len)
            slice.get(b)
            return String(b, StandardCharsets.UTF_8)
        }
        val url = readStr() ?: return null
        val hCount = readInt() ?: return null
        if (hCount < 0) return null
        val headers = ArrayList<Pair<String, String>>(hCount)
        for (i in 0 until hCount) {
            val k = readStr() ?: return null
            val v = readStr() ?: return null
            headers.add(k to v)
        }
        val pCount = readInt() ?: return null
        if (pCount < 0) return null
        val protocols = ArrayList<String>(pCount)
        for (i in 0 until pCount) {
            protocols.add(readStr() ?: return null)
        }
        return if (slice.remaining() == 0) Triple(url, headers, protocols) else null
    }

    private fun encodeWsHeaders(headers: List<Pair<String, String>>): ByteArray {
        if (headers.isEmpty()) return ByteArray(0)
        val pairs = ArrayList<Pair<ByteArray, ByteArray>>(headers.size)
        var total = 4
        for ((k, v) in headers) {
            val kb = k.toByteArray(StandardCharsets.UTF_8)
            val vb = v.toByteArray(StandardCharsets.UTF_8)
            pairs.add(kb to vb)
            total += 8 + kb.size + vb.size
        }
        val out = ByteBuffer.allocate(total).order(ByteOrder.LITTLE_ENDIAN)
        out.putInt(pairs.size)
        for ((kb, vb) in pairs) {
            out.putInt(kb.size)
            out.put(kb)
            out.putInt(vb.size)
            out.put(vb)
        }
        return out.array()
    }
}
