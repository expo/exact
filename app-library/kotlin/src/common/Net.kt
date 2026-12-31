// HTTP requests, streaming replies, streaming/file uploads, foreground progress, and background
// transfers (LLP 1279.000 D2, D3, step 5b). Shared unchanged between JVM/Android and WebAssembly.
package exact.app

internal sealed class HttpBodySource {
    data object None : HttpBodySource()
    class Bytes(val bytes: ByteArray) : HttpBodySource()
    class Stream(val stream: Http.BodyStream) : HttpBodySource()
    class File(val path: String, val offset: Long?, val length: Long?) : HttpBodySource()
}

/** HTTP requests, streaming I/O, and background transfers executed by Exact. */
object Http {
    data class Header(val name: String, val value: String)

    sealed class Timeout {
        /** Ends only silence, not a long transfer. */
        data object Idle : Timeout()
        /** No time limit. */
        data object None : Timeout()
        /** Ends the request after this many milliseconds in all. */
        data class Milliseconds(val ms: Long) : Timeout()
    }

    /** Category of a network or WebSocket failure reported by the host. */
    enum class ErrorKind(val wire: Int, val wireCode: String) {
        OTHER(Abi.NET_ERR_OTHER, "E_NETWORK"),
        TIMEOUT(Abi.NET_ERR_TIMEOUT, "E_TIMEOUT"),
        NO_CONNECTION(Abi.NET_ERR_NO_CONNECTION, "E_NO_CONNECTION"),
        NAME_NOT_FOUND(Abi.NET_ERR_NAME_NOT_FOUND, "E_NAME_NOT_FOUND"),
        TLS(Abi.NET_ERR_TLS, "E_TLS"),
        REFUSED_BY_GRANT(Abi.NET_ERR_REFUSED_BY_GRANT, "E_GRANT"),
        CANCELLED(Abi.NET_ERR_CANCELLED, "E_CANCELLED"),
        HTTP_STATUS(Abi.NET_ERR_HTTP_STATUS, "E_HTTP_STATUS"),
        INVALID_INPUT(Abi.NET_ERR_INVALID_INPUT, "E_INVALID"),
        PROTOCOL(Abi.NET_ERR_PROTOCOL, "E_PROTOCOL");

        companion object {
            fun fromWire(code: Int): ErrorKind = when (code) {
                Abi.NET_ERR_TIMEOUT -> TIMEOUT
                Abi.NET_ERR_NO_CONNECTION -> NO_CONNECTION
                Abi.NET_ERR_NAME_NOT_FOUND -> NAME_NOT_FOUND
                Abi.NET_ERR_TLS -> TLS
                Abi.NET_ERR_REFUSED_BY_GRANT -> REFUSED_BY_GRANT
                Abi.NET_ERR_CANCELLED -> CANCELLED
                Abi.NET_ERR_HTTP_STATUS -> HTTP_STATUS
                Abi.NET_ERR_INVALID_INPUT -> INVALID_INPUT
                Abi.NET_ERR_PROTOCOL -> PROTOCOL
                else -> OTHER
            }
        }
    }

    /** Typed HTTP error extending [ExactError] so callers can catch either cleanly. */
    class Error(
        val kind: ErrorKind,
        override val message: String,
    ) : ExactError(kind.wireCode, message) {
        companion object {
            internal fun fromWire(kindCode: Int, message: String): Error =
                Error(ErrorKind.fromWire(kindCode), message)
        }
    }

    /** Foreground upload or download progress snapshot delivered on Exact's turn thread. */
    data class Progress(
        val upload: Boolean,
        val bytesDone: Long,
        val bytesTotal: Long?,
    )

    class Request internal constructor(
        val method: String,
        val url: String,
        val headers: List<Header> = emptyList(),
        val body: ByteArray? = null,
        val timeout: Timeout = Timeout.Idle,
        internal val bodySource: HttpBodySource = if (body != null) HttpBodySource.Bytes(body) else HttpBodySource.None,
        internal val progressHandler: ((Progress) -> Unit)? = null,
    ) {
        constructor(
            method: String,
            url: String,
            headers: List<Header> = emptyList(),
            body: ByteArray? = null,
            timeout: Timeout = Timeout.Idle,
        ) : this(
            method = method,
            url = url,
            headers = headers,
            body = body,
            timeout = timeout,
            bodySource = if (body != null) HttpBodySource.Bytes(body) else HttpBodySource.None,
            progressHandler = null,
        )

        fun header(name: String, value: String): Request = Request(
            method = method,
            url = url,
            headers = headers + Header(name, value),
            body = body,
            timeout = timeout,
            bodySource = bodySource,
            progressHandler = progressHandler,
        )

        fun bearer(token: String): Request = header("Authorization", "Bearer $token")

        fun body(body: ByteArray): Request = Request(
            method = method,
            url = url,
            headers = headers,
            body = body,
            timeout = timeout,
            bodySource = HttpBodySource.Bytes(body),
            progressHandler = progressHandler,
        )

        fun body(body: String): Request = body(body.encodeToByteArray())

        fun bodyStream(stream: BodyStream): Request = Request(
            method = method,
            url = url,
            headers = headers,
            body = null,
            timeout = timeout,
            bodySource = HttpBodySource.Stream(stream),
            progressHandler = progressHandler,
        )

        fun bodyFile(path: String): Request = Request(
            method = method,
            url = url,
            headers = headers,
            body = null,
            timeout = timeout,
            bodySource = HttpBodySource.File(path, null, null),
            progressHandler = progressHandler,
        )

        fun bodyFileRange(path: String, offset: Long, length: Long): Request = Request(
            method = method,
            url = url,
            headers = headers,
            body = null,
            timeout = timeout,
            bodySource = HttpBodySource.File(path, offset, length),
            progressHandler = progressHandler,
        )

        fun <T> json(encoder: ExactJsonEncoder<T>, value: T): Request =
            header("Content-Type", "application/json").body(encodeJsonBytes(encoder, value))

        fun json(value: String): Request = json(JsonCodecs.string, value)

        fun json(value: Double): Request = json(JsonCodecs.number, value)

        fun json(value: Boolean): Request = json(JsonCodecs.bool, value)

        fun timeout(milliseconds: Long): Request = Request(
            method = method,
            url = url,
            headers = headers,
            body = body,
            timeout = Timeout.Milliseconds(maxOf(1L, milliseconds)),
            bodySource = bodySource,
            progressHandler = progressHandler,
        )

        fun noTimeout(): Request = Request(
            method = method,
            url = url,
            headers = headers,
            body = body,
            timeout = Timeout.None,
            bodySource = bodySource,
            progressHandler = progressHandler,
        )

        /** Registers a progress callback run on Exact's turn thread as bytes are sent or received. */
        fun onProgress(handler: (Progress) -> Unit): Request = Request(
            method = method,
            url = url,
            headers = headers,
            body = body,
            timeout = timeout,
            bodySource = bodySource,
            progressHandler = handler,
        )

        /** Sends the request and buffers the full reply body. */
        suspend fun send(): Reply {
            val fast = progressHandler == null &&
                (bodySource is HttpBodySource.None || bodySource is HttpBodySource.Bytes)
            if (fast) {
                return Http.send(method, url, headers, body, timeout)
            }
            val reply = open()
            reply.use { r ->
                val data = r.bytes()
                return Reply(r.status, r.headers, data)
            }
        }

        /** Sends the request and returns a streaming reply whose body chunks are pulled on demand. */
        suspend fun open(): StreamReply {
            val ctx = currentCallContextAnyThread()
            return ctx.runtime.net.httpOpenStream(ctx.callId, this)
        }

        /** Sends the request and streams the reply directly into an app-private file at [path]. */
        suspend fun saveToFile(path: String): FileReply {
            val ctx = currentCallContextAnyThread()
            return ctx.runtime.net.httpSaveToFile(ctx.callId, this, path)
        }
    }

    class Reply(
        val status: Int,
        val headers: List<Header> = emptyList(),
        val body: ByteArray,
    ) {
        /** Finds the first header whose name matches without regard to ASCII case. */
        fun header(name: String): String? = findHeader(headers, name)

        /** Decodes the reply body as strict UTF-8 text. */
        fun text(): String = decodeStrictUtf8(body)

        /** Decodes the reply body as strict RFC 8259 JSON using [decoder]. */
        fun <T> json(decoder: ExactJsonDecoder<T>): T = decodeJson(decoder, body)

        override fun equals(other: Any?): Boolean =
            other is Reply && status == other.status && headers == other.headers && body.contentEquals(other.body)

        override fun hashCode(): Int = (31 * status + headers.hashCode()) * 31 + body.contentHashCode()
    }

    /** Streaming HTTP response whose body chunks arrive on demand with host backpressure. */
    class StreamReply internal constructor(
        private val runtime: Runtime,
        private val shared: SharedState,
        private val requestId: Long,
        val status: Int,
        val headers: List<Header>,
    ) : AutoCloseable {
        private var finished = false

        fun header(name: String): String? = findHeader(headers, name)

        /** Pulls the next non-empty chunk, or `null` once the body ends. */
        suspend fun chunk(): ByteArray? {
            if (finished) return null
            val ctx = currentCallContextAnyThread()
            if (ctx.runtime !== runtime) {
                throw Error(ErrorKind.INVALID_INPUT, "reply belongs to another library")
            }
            val next = runtime.net.httpNextChunk(ctx.callId, requestId)
            if (next == null) finished = true
            return next
        }

        /** Reads the remaining body chunks into a single [ByteArray]. */
        suspend fun bytes(): ByteArray {
            val chunks = ArrayList<ByteArray>()
            var total = 0
            while (true) {
                val c = chunk() ?: break
                chunks.add(c)
                total += c.size
            }
            if (chunks.isEmpty()) return ByteArray(0)
            if (chunks.size == 1) return chunks[0]
            val out = ByteArray(total)
            var pos = 0
            for (c in chunks) {
                c.copyInto(out, pos)
                pos += c.size
            }
            return out
        }

        /** Reads the remaining body chunks and decodes them as strict UTF-8 text. */
        suspend fun text(): String = decodeStrictUtf8(bytes())

        /** Cancels the stream early if the body has not finished. Safe to call from any thread. */
        override fun close() {
            if (!finished) {
                finished = true
                shared.scheduleHttpCancel(requestId)
            }
        }
    }

    /** Reply metadata for a response saved directly into an app-private file via [Request.saveToFile]. */
    data class FileReply(
        val status: Int,
        val headers: List<Header>,
        val bytesWritten: Long,
    ) {
        fun header(name: String): String? = findHeader(headers, name)
    }

    /** Sender side of a streaming HTTP request body created with [bodyChannel] or [bodyChannelLen]. */
    class BodySender internal constructor(
        private val runtime: Runtime,
        private val shared: SharedState,
        private val state: UploadChannelState,
    ) : AutoCloseable {
        /** Sends [bytes] respecting host upload backpressure. */
        suspend fun send(bytes: ByteArray) {
            if (bytes.isEmpty()) return
            val ctx = currentCallContextAnyThread()
            if (ctx.runtime !== runtime) {
                throw Error(ErrorKind.INVALID_INPUT, "body sender belongs to another library")
            }
            runtime.net.httpSendBody(ctx.callId, state, bytes)
        }

        /** Sends UTF-8 [text] respecting host upload backpressure. */
        suspend fun send(text: String) = send(text.encodeToByteArray())

        /** Signals EOF to the host so the upload finishes cleanly. Safe to call from any thread. */
        override fun close() {
            if (!state.closed) {
                state.closed = true
                shared.scheduleHttpBodyEof(state)
            }
        }
    }

    /** Receiver side passed to [Request.bodyStream]. */
    class BodyStream internal constructor(
        internal val state: UploadChannelState,
        internal val length: Long?,
    )

    /** Creates an indeterminate-length `(BodySender, BodyStream)` pair for streaming uploads. */
    suspend fun bodyChannel(): Pair<BodySender, BodyStream> = bodyChannelImpl(null)

    /** Creates a known-length `(BodySender, BodyStream)` pair for streaming uploads. */
    suspend fun bodyChannelLen(length: Long): Pair<BodySender, BodyStream> = bodyChannelImpl(length)

    private suspend fun bodyChannelImpl(length: Long?): Pair<BodySender, BodyStream> {
        val ctx = currentCallContextAnyThread()
        val state = UploadChannelState()
        return Pair(
            BodySender(ctx.runtime, ctx.runtime.shared, state),
            BodyStream(state, length),
        )
    }

    // --- Background Transfers ---

    enum class TransferDirection(val wireName: String) {
        DOWNLOAD("download"),
        UPLOAD("upload");

        companion object {
            fun fromWire(raw: String): TransferDirection? = when (raw) {
                "download" -> DOWNLOAD
                "upload" -> UPLOAD
                else -> null
            }
        }
    }

    enum class TransferState(val wireName: String) {
        QUEUED("queued"),
        RUNNING("running"),
        COMPLETED("completed"),
        FAILED("failed"),
        CANCELLED("cancelled");

        companion object {
            fun fromWire(raw: String): TransferState? = when (raw) {
                "queued" -> QUEUED
                "running" -> RUNNING
                "completed" -> COMPLETED
                "failed" -> FAILED
                "cancelled" -> CANCELLED
                else -> null
            }
        }
    }

    data class TransferInfo(
        val id: String,
        val direction: TransferDirection,
        val url: String,
        val path: String,
        val state: TransferState,
        val bytesDone: Long,
        val bytesTotal: Long?,
        val status: Int?,
        val error: String?,
        val responseHeaders: List<Header>,
        val responseBody: ByteArray?,
    ) {
        override fun equals(other: Any?): Boolean {
            if (this === other) return true
            if (other !is TransferInfo) return false
            return id == other.id &&
                direction == other.direction &&
                url == other.url &&
                path == other.path &&
                state == other.state &&
                bytesDone == other.bytesDone &&
                bytesTotal == other.bytesTotal &&
                status == other.status &&
                error == other.error &&
                responseHeaders == other.responseHeaders &&
                ((responseBody == null && other.responseBody == null) ||
                    (responseBody != null && other.responseBody != null && responseBody.contentEquals(other.responseBody)))
        }

        override fun hashCode(): Int {
            var r = id.hashCode()
            r = 31 * r + direction.hashCode()
            r = 31 * r + url.hashCode()
            r = 31 * r + path.hashCode()
            r = 31 * r + state.hashCode()
            r = 31 * r + bytesDone.hashCode()
            r = 31 * r + (bytesTotal?.hashCode() ?: 0)
            r = 31 * r + (status ?: 0)
            r = 31 * r + (error?.hashCode() ?: 0)
            r = 31 * r + responseHeaders.hashCode()
            r = 31 * r + (responseBody?.contentHashCode() ?: 0)
            return r
        }

        companion object {
            internal fun fromWire(v: Value): TransferInfo {
                val items = (v as? Value.List)?.items
                    ?: throw ExactError.code("E_PROTOCOL", "malformed transfer info")
                if (items.size != 11) {
                    throw ExactError.code("E_PROTOCOL", "malformed transfer info")
                }
                val id = items[0].text ?: throw ExactError.code("E_PROTOCOL", "missing transfer id")
                val dir = items[1].text?.let(TransferDirection::fromWire)
                    ?: throw ExactError.code("E_PROTOCOL", "bad transfer direction")
                val url = items[2].text ?: throw ExactError.code("E_PROTOCOL", "missing transfer url")
                val path = items[3].text ?: throw ExactError.code("E_PROTOCOL", "missing transfer path")
                val state = items[4].text?.let(TransferState::fromWire)
                    ?: throw ExactError.code("E_PROTOCOL", "bad transfer state")
                val bytesDone = items[5].whole
                    ?: throw ExactError.code("E_PROTOCOL", "bad transfer bytesDone")
                val bytesTotal = (items[6] as? Value.Option)?.value?.whole
                val status = (items[7] as? Value.Option)?.value?.wholeInt
                val error = (items[8] as? Value.Option)?.value?.text
                val headers = decodeExactHeaders(items[9])
                    ?: throw ExactError.code("E_PROTOCOL", "bad transfer headers")
                val bodyOpt = (items[10] as? Value.Option)?.value?.text
                val body = if (bodyOpt != null) decodeExactBase64(bodyOpt) else null
                return TransferInfo(
                    id = id,
                    direction = dir,
                    url = url,
                    path = path,
                    state = state,
                    bytesDone = bytesDone,
                    bytesTotal = bytesTotal,
                    status = status,
                    error = error,
                    responseHeaders = headers,
                    responseBody = body,
                )
            }
        }
    }

    sealed class TransferEvent {
        abstract val id: String

        data class Progress(
            override val id: String,
            val bytesDone: Long,
            val bytesTotal: Long?,
        ) : TransferEvent()

        data class Completed(
            override val id: String,
            val bytesDone: Long,
            val status: Int,
            val responseHeaders: List<Header>,
            val responseBody: ByteArray?,
        ) : TransferEvent() {
            override fun equals(other: Any?): Boolean {
                if (this === other) return true
                if (other !is Completed) return false
                return id == other.id &&
                    bytesDone == other.bytesDone &&
                    status == other.status &&
                    responseHeaders == other.responseHeaders &&
                    ((responseBody == null && other.responseBody == null) ||
                        (responseBody != null && other.responseBody != null && responseBody.contentEquals(other.responseBody)))
            }

            override fun hashCode(): Int {
                var r = id.hashCode()
                r = 31 * r + bytesDone.hashCode()
                r = 31 * r + status
                r = 31 * r + responseHeaders.hashCode()
                r = 31 * r + (responseBody?.contentHashCode() ?: 0)
                return r
            }
        }

        data class Failed(
            override val id: String,
            val message: String,
            val status: Int?,
        ) : TransferEvent()

        data class Cancelled(override val id: String) : TransferEvent()

        companion object {
            internal fun fromWire(
                id: String,
                kind: Int,
                bytesDone: Long,
                bytesTotal: Long?,
                status: Int?,
                error: String?,
                responseHeaders: List<Header>,
                responseBody: ByteArray?,
            ): TransferEvent? = when (kind) {
                Abi.TRANSFER_EVENT_PROGRESS -> Progress(id, bytesDone, bytesTotal)
                Abi.TRANSFER_EVENT_COMPLETED -> Completed(
                    id = id,
                    bytesDone = bytesDone,
                    status = status ?: 200,
                    responseHeaders = responseHeaders,
                    responseBody = responseBody,
                )
                Abi.TRANSFER_EVENT_FAILED -> Failed(id, error ?: "transfer failed", status)
                Abi.TRANSFER_EVENT_CANCELLED -> Cancelled(id)
                else -> null
            }
        }
    }

    /** Builder for scheduling a persistent OS background download or upload. */
    class TransferBuilder internal constructor(
        private val direction: TransferDirection,
        private val id: String,
        private val method: String,
        private val url: String,
        private val path: String,
        private val headers: List<Header> = emptyList(),
        private val allowsExpensive: Boolean = true,
        private val allowsConstrained: Boolean = true,
        private val requiresCharging: Boolean = false,
        private val requiresUnmetered: Boolean = false,
    ) {
        fun header(name: String, value: String): TransferBuilder = TransferBuilder(
            direction, id, method, url, path, headers + Header(name, value),
            allowsExpensive, allowsConstrained, requiresCharging, requiresUnmetered,
        )

        fun bearer(token: String): TransferBuilder = header("Authorization", "Bearer $token")

        fun allowsExpensive(value: Boolean): TransferBuilder = TransferBuilder(
            direction, id, method, url, path, headers,
            value, allowsConstrained, requiresCharging, requiresUnmetered,
        )

        fun allowsConstrained(value: Boolean): TransferBuilder = TransferBuilder(
            direction, id, method, url, path, headers,
            allowsExpensive, value, requiresCharging, requiresUnmetered,
        )

        fun requiresCharging(value: Boolean): TransferBuilder = TransferBuilder(
            direction, id, method, url, path, headers,
            allowsExpensive, allowsConstrained, value, requiresUnmetered,
        )

        fun requiresUnmetered(value: Boolean): TransferBuilder = TransferBuilder(
            direction, id, method, url, path, headers,
            allowsExpensive, allowsConstrained, requiresCharging, value,
        )

        suspend fun start(): TransferInfo {
            val ctx = currentCallContextAnyThread()
            val encodedHeaders = encodeExactHeaders(headers)
            val action: Int
            val extra: Value
            if (direction == TransferDirection.DOWNLOAD) {
                action = Abi.TRANSFER_START_DOWNLOAD
                extra = Value.List(
                    listOf(
                        Value.Text(url),
                        encodedHeaders,
                        Value.Text(path),
                        Value.Bool(allowsExpensive),
                        Value.Bool(allowsConstrained),
                        Value.Bool(requiresCharging),
                        Value.Bool(requiresUnmetered),
                    )
                )
            } else {
                action = Abi.TRANSFER_START_UPLOAD
                extra = Value.List(
                    listOf(
                        Value.Text(method),
                        Value.Text(url),
                        encodedHeaders,
                        Value.Text(path),
                        Value.Bool(allowsExpensive),
                        Value.Bool(allowsConstrained),
                        Value.Bool(requiresCharging),
                        Value.Bool(requiresUnmetered),
                    )
                )
            }
            val raw = ctx.runtime.net.transferOp(ctx.callId, action, id, extra)
            return TransferInfo.fromWire(raw)
        }
    }

    /** Stream of background transfer lifecycle events. Wrap with `.asFlow()` when using coroutines. */
    class TransferEvents internal constructor(
        private val runtime: Runtime,
        private val shared: SharedState,
        private val subId: Long,
    ) : AutoCloseable {
        private var closed = false

        suspend fun next(): TransferEvent? {
            if (closed) return null
            val ctx = currentCallContextAnyThread()
            if (ctx.runtime !== runtime) return null
            return runtime.net.nextTransferEvent(ctx.callId, subId)
        }

        override fun close() {
            if (!closed) {
                closed = true
                shared.scheduleUnsubscribeTransfer(subId)
            }
        }
    }

    fun backgroundDownload(id: String, url: String, toPath: String): TransferBuilder =
        TransferBuilder(TransferDirection.DOWNLOAD, id, "GET", url, toPath)

    fun backgroundUpload(
        id: String,
        url: String,
        fromPath: String,
        method: String = "PUT",
    ): TransferBuilder = TransferBuilder(TransferDirection.UPLOAD, id, method, url, fromPath)

    suspend fun backgroundTransfers(): List<TransferInfo> {
        val ctx = currentCallContextAnyThread()
        val raw = ctx.runtime.net.transferOp(ctx.callId, Abi.TRANSFER_LIST, "", Value.Unit)
        val items = (raw as? Value.List)?.items
            ?: throw ExactError.code("E_PROTOCOL", "malformed transfer list")
        return items.map { TransferInfo.fromWire(it) }
    }

    suspend fun backgroundTransfer(id: String): TransferInfo? {
        val ctx = currentCallContextAnyThread()
        val raw = ctx.runtime.net.transferOp(ctx.callId, Abi.TRANSFER_STATUS, id, Value.Unit)
        val opt = raw as? Value.Option
            ?: throw ExactError.code("E_PROTOCOL", "malformed transfer status")
        return opt.value?.let { TransferInfo.fromWire(it) }
    }

    suspend fun cancelBackgroundTransfer(id: String) {
        val ctx = currentCallContextAnyThread()
        ctx.runtime.net.transferOp(ctx.callId, Abi.TRANSFER_CANCEL, id, Value.Unit)
    }

    suspend fun forgetBackgroundTransfer(id: String) {
        val ctx = currentCallContextAnyThread()
        ctx.runtime.net.transferOp(ctx.callId, Abi.TRANSFER_FORGET, id, Value.Unit)
    }

    suspend fun transferEvents(): TransferEvents {
        val ctx = currentCallContextAnyThread()
        ctx.runtime.ensureTurnThread()
        val subId = ctx.runtime.net.subscribeTransfers()
        return TransferEvents(ctx.runtime, ctx.runtime.shared, subId)
    }

    // --- Standard HTTP helpers ---

    fun request(method: String, url: String): Request = Request(method, url)

    fun get(url: String): Request = Request("GET", url)

    fun post(url: String): Request = Request("POST", url)

    fun post(url: String, body: ByteArray): Request = Request("POST", url, emptyList(), body)

    fun post(url: String, body: String): Request =
        Request("POST", url, emptyList(), body.encodeToByteArray())

    fun put(url: String): Request = Request("PUT", url)

    fun patch(url: String): Request = Request("PATCH", url)

    fun delete(url: String): Request = Request("DELETE", url)

    suspend fun send(
        method: String,
        url: String,
        headers: List<Header> = emptyList(),
        body: ByteArray? = null,
        timeout: Timeout = Timeout.Idle,
    ): Reply {
        val ctx = currentCallContextAnyThread()
        return ctx.runtime.send(ctx.callId, method, url, headers, body, timeout)
    }
}

internal fun findHeader(headers: List<Http.Header>, name: String): String? {
    for (header in headers) {
        if (asciiEqualsIgnoreCase(header.name, name)) return header.value
    }
    return null
}

private fun asciiEqualsIgnoreCase(a: String, b: String): Boolean {
    if (a.length != b.length) return false
    for (i in 0 until a.length) {
        var ca = a[i].code
        var cb = b[i].code
        if (ca in 65..90) ca += 32
        if (cb in 65..90) cb += 32
        if (ca != cb) return false
    }
    return true
}

internal fun decodeStrictUtf8(bytes: ByteArray): String = try {
    bytes.decodeToString(throwOnInvalidSequence = true)
} catch (_: Exception) {
    throw ExactError.code("E_TEXT", "reply body is not valid UTF-8")
}

internal fun encodeExactHeaders(headers: List<Http.Header>): Value = Value.List(
    headers.map { Value.List(listOf(Value.Text(it.name), Value.Text(it.value))) }
)

internal fun decodeExactHeaders(value: Value): List<Http.Header>? {
    val raw = (value as? Value.List)?.items ?: return null
    val out = ArrayList<Http.Header>(raw.size)
    for (pair in raw) {
        val items = (pair as? Value.List)?.items ?: return null
        if (items.size != 2) return null
        val name = items[0].text ?: return null
        val v = items[1].text ?: return null
        out.add(Http.Header(name, v))
    }
    return out
}

internal fun decodeExactBase64(input: String): ByteArray? {
    var acc = 0
    var bits = 0
    val out = ByteBuilder((input.length * 3) / 4 + 4)
    var sawPad = false
    for (ch in input) {
        val c = ch.code
        if (c == ' '.code || c == '\n'.code || c == '\r'.code || c == '\t'.code) continue
        if (c == '='.code) {
            sawPad = true
            continue
        }
        if (sawPad) return null
        val v = when (c) {
            in 'A'.code..'Z'.code -> c - 'A'.code
            in 'a'.code..'z'.code -> c - 'a'.code + 26
            in '0'.code..'9'.code -> c - '0'.code + 52
            '+'.code, '-'.code -> 62
            '/'.code, '_'.code -> 63
            else -> return null
        }
        acc = (acc shl 6) or v
        bits += 6
        if (bits >= 8) {
            bits -= 8
            out.putByte((acc ushr bits) and 0xff)
        }
    }
    return out.toByteArray()
}
