// WebSocket client with credit-paced backpressure, split sender/receiver halves, and clean close
// handshake (LLP 1279 step 5b). Shared unchanged between JVM/Android and WebAssembly.
package exact.app

/**
 * Full-duplex WebSocket connection backed by Exact's grants-checked network service.
 *
 * Read incoming frames with [recv] (or `.asFlow()` when `kotlinx.coroutines` is enabled), write
 * frames with [sendText] / [sendBinary] / [send] / [ping], or call [split] to drive sending and
 * receiving concurrently from sibling tasks.
 */
class Socket internal constructor(
    private val runtime: Runtime,
    private val shared: SharedState,
    internal val socketId: Long,
    val protocol: String,
    val headers: List<Http.Header>,
    private val state: WsSocketState,
) : AutoCloseable {
    /** One WebSocket message frame. */
    sealed class Message {
        data class Text(val text: String) : Message()

        class Binary(val bytes: ByteArray) : Message() {
            override fun equals(other: Any?): Boolean =
                other is Binary && bytes.contentEquals(other.bytes)

            override fun hashCode(): Int = bytes.contentHashCode()
        }

        class Ping(val bytes: ByteArray) : Message() {
            override fun equals(other: Any?): Boolean =
                other is Ping && bytes.contentEquals(other.bytes)

            override fun hashCode(): Int = bytes.contentHashCode()
        }

        class Pong(val bytes: ByteArray) : Message() {
            override fun equals(other: Any?): Boolean =
                other is Pong && bytes.contentEquals(other.bytes)

            override fun hashCode(): Int = bytes.contentHashCode()
        }
    }

    /** Close handshake metadata reported by the host when a socket closes. */
    data class CloseInfo(
        val code: Int,
        val reason: String,
        val clean: Boolean,
    )

    /** Typed WebSocket failure extending [ExactError] so callers can catch either cleanly. */
    class Error(
        val kind: Http.ErrorKind,
        override val message: String,
        val status: Int? = null,
        val headers: List<Http.Header> = emptyList(),
    ) : ExactError(codeOf(kind), message) {
        companion object {
            private fun codeOf(kind: Http.ErrorKind): String = when (kind) {
                Http.ErrorKind.TIMEOUT -> "E_TIMEOUT"
                Http.ErrorKind.REFUSED_BY_GRANT -> "E_DENIED"
                Http.ErrorKind.CANCELLED -> "E_CANCELLED"
                Http.ErrorKind.INVALID_INPUT -> "E_INVALID"
                Http.ErrorKind.PROTOCOL -> "E_PROTOCOL"
                else -> "E_SOCKET"
            }

            internal fun fromWire(
                kindCode: Int,
                message: String,
                status: Int? = null,
                headers: List<Http.Header> = emptyList(),
            ): Error {
                val kind = if (status != null) {
                    Http.ErrorKind.HTTP_STATUS
                } else {
                    Http.ErrorKind.fromWire(kindCode)
                }
                return Error(kind, message, status, headers)
            }
        }
    }

    /** Builder for establishing a WebSocket connection. */
    class Connect internal constructor(
        private val url: String,
        private val headers: List<Http.Header> = emptyList(),
        private val protocols: List<String> = emptyList(),
    ) {
        fun header(name: String, value: String): Connect =
            Connect(url, headers + Http.Header(name, value), protocols)

        fun bearer(token: String): Connect = header("Authorization", "Bearer $token")

        fun protocol(name: String): Connect = Connect(url, headers, protocols + name)

        fun protocols(names: Iterable<String>): Connect = Connect(url, headers, protocols + names)

        suspend fun open(): Socket {
            val ctx = currentCallContextAnyThread()
            return ctx.runtime.net.wsConnect(ctx.callId, url, headers, protocols)
        }
    }

    companion object {
        fun connect(url: String): Connect = Connect(url)

        suspend fun open(
            url: String,
            headers: List<Http.Header> = emptyList(),
            protocols: List<String> = emptyList(),
        ): Socket {
            val ctx = currentCallContextAnyThread()
            return ctx.runtime.net.wsConnect(ctx.callId, url, headers, protocols)
        }
    }

    fun header(name: String): String? = findHeader(headers, name)

    /** Splits this socket into independent send and receive handles sharing the same connection. */
    fun split(): Pair<SocketSender, SocketReceiver> = Pair(
        SocketSender(runtime, shared, socketId, state),
        SocketReceiver(runtime, shared, socketId, state),
    )

    suspend fun sendText(text: String) {
        val ctx = currentCallContextAnyThread()
        checkRuntime(ctx)
        runtime.net.wsSend(ctx.callId, socketId, state, Abi.WS_TEXT, text.encodeToByteArray())
    }

    suspend fun sendBinary(bytes: ByteArray) {
        val ctx = currentCallContextAnyThread()
        checkRuntime(ctx)
        runtime.net.wsSend(ctx.callId, socketId, state, Abi.WS_BINARY, bytes)
    }

    suspend fun send(message: Message) {
        when (message) {
            is Message.Text -> sendText(message.text)
            is Message.Binary -> sendBinary(message.bytes)
            is Message.Ping -> ping(message.bytes)
            is Message.Pong -> {
                val ctx = currentCallContextAnyThread()
                checkRuntime(ctx)
                runtime.net.wsSend(ctx.callId, socketId, state, Abi.WS_PONG, message.bytes)
            }
        }
    }

    suspend fun ping(payload: ByteArray = ByteArray(0)) {
        val ctx = currentCallContextAnyThread()
        checkRuntime(ctx)
        runtime.net.wsSend(ctx.callId, socketId, state, Abi.WS_PING, payload)
    }

    /** Suspends until every previously sent frame has been acknowledged by the host. */
    suspend fun flush() {
        val ctx = currentCallContextAnyThread()
        checkRuntime(ctx)
        runtime.net.wsFlush(ctx.callId, state)
    }

    /** Receives the next message frame, or `null` once the socket closes cleanly. */
    suspend fun recv(): Message? {
        val ctx = currentCallContextAnyThread()
        checkRuntime(ctx)
        return runtime.net.wsRecv(ctx.callId, socketId, state)
    }

    /** Initiates a graceful close handshake and awaits the peer's close frame. */
    suspend fun close(code: Int, reason: String = ""): CloseInfo {
        val ctx = currentCallContextAnyThread()
        checkRuntime(ctx)
        return runtime.net.wsClose(ctx.callId, socketId, state, code, reason)
    }

    fun closeInfo(): CloseInfo? = state.closed

    /** Schedules an asynchronous normal close if the socket is still open. */
    override fun close() {
        if (!state.closeSent && state.closed == null) {
            shared.scheduleWsClose(socketId)
        }
    }

    private fun checkRuntime(ctx: CallContext) {
        if (ctx.runtime !== runtime) {
            throw Error(Http.ErrorKind.INVALID_INPUT, "socket belongs to another library")
        }
    }
}

/** Write half returned by [Socket.split]. */
class SocketSender internal constructor(
    private val runtime: Runtime,
    private val shared: SharedState,
    private val socketId: Long,
    private val state: WsSocketState,
) : AutoCloseable {
    suspend fun sendText(text: String) {
        val ctx = currentCallContextAnyThread()
        if (ctx.runtime !== runtime) {
            throw Socket.Error(Http.ErrorKind.INVALID_INPUT, "socket belongs to another library")
        }
        runtime.net.wsSend(ctx.callId, socketId, state, Abi.WS_TEXT, text.encodeToByteArray())
    }

    suspend fun sendBinary(bytes: ByteArray) {
        val ctx = currentCallContextAnyThread()
        if (ctx.runtime !== runtime) {
            throw Socket.Error(Http.ErrorKind.INVALID_INPUT, "socket belongs to another library")
        }
        runtime.net.wsSend(ctx.callId, socketId, state, Abi.WS_BINARY, bytes)
    }

    suspend fun send(message: Socket.Message) {
        when (message) {
            is Socket.Message.Text -> sendText(message.text)
            is Socket.Message.Binary -> sendBinary(message.bytes)
            is Socket.Message.Ping -> ping(message.bytes)
            is Socket.Message.Pong -> {
                val ctx = currentCallContextAnyThread()
                if (ctx.runtime !== runtime) {
                    throw Socket.Error(Http.ErrorKind.INVALID_INPUT, "socket belongs to another library")
                }
                runtime.net.wsSend(ctx.callId, socketId, state, Abi.WS_PONG, message.bytes)
            }
        }
    }

    suspend fun ping(payload: ByteArray = ByteArray(0)) {
        val ctx = currentCallContextAnyThread()
        if (ctx.runtime !== runtime) {
            throw Socket.Error(Http.ErrorKind.INVALID_INPUT, "socket belongs to another library")
        }
        runtime.net.wsSend(ctx.callId, socketId, state, Abi.WS_PING, payload)
    }

    suspend fun flush() {
        val ctx = currentCallContextAnyThread()
        if (ctx.runtime !== runtime) {
            throw Socket.Error(Http.ErrorKind.INVALID_INPUT, "socket belongs to another library")
        }
        runtime.net.wsFlush(ctx.callId, state)
    }

    suspend fun close(code: Int, reason: String = ""): Socket.CloseInfo {
        val ctx = currentCallContextAnyThread()
        if (ctx.runtime !== runtime) {
            throw Socket.Error(Http.ErrorKind.INVALID_INPUT, "socket belongs to another library")
        }
        return runtime.net.wsClose(ctx.callId, socketId, state, code, reason)
    }

    override fun close() {
        if (!state.closeSent && state.closed == null) {
            shared.scheduleWsClose(socketId)
        }
    }
}

/** Read half returned by [Socket.split]. */
class SocketReceiver internal constructor(
    private val runtime: Runtime,
    private val shared: SharedState,
    private val socketId: Long,
    private val state: WsSocketState,
) : AutoCloseable {
    suspend fun recv(): Socket.Message? {
        val ctx = currentCallContextAnyThread()
        if (ctx.runtime !== runtime) {
            throw Socket.Error(Http.ErrorKind.INVALID_INPUT, "socket belongs to another library")
        }
        return runtime.net.wsRecv(ctx.callId, socketId, state)
    }

    fun closeInfo(): Socket.CloseInfo? = state.closed

    override fun close() {
        if (!state.closeSent && state.closed == null) {
            shared.scheduleWsClose(socketId)
        }
    }
}
