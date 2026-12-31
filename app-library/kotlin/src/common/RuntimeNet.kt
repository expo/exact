// Per-opening networking runtime for streaming HTTP, uploads, background transfers, and
// WebSockets (LLP 1279 step 5b). Shared unchanged between JVM/Android and WebAssembly.
package exact.app

private const val HTTP_UPLOAD_CHUNK_BYTES = 256 * 1024
private const val WS_MAX_READ_CREDITS = 32
private const val WS_MAX_IN_FLIGHT_FRAMES = 64
private const val WS_MAX_IN_FLIGHT_BYTES = 256 * 1024

internal class UploadChannelState {
    var requestId: Long? = null
    var wantBytes: Long = 0L
    var wantWaiter: Waiter<Unit>? = null
    var closed: Boolean = false
    var eofSent: Boolean = false
    var failed: Http.Error? = null
    var pendingSend: ByteArray? = null
}

internal data class HttpHeadInfo(val status: Int, val headers: List<Http.Header>)

internal class HttpStreamState(
    val callId: Long,
    val progress: ((Http.Progress) -> Unit)?,
    val upload: UploadChannelState?,
) {
    var head: Result<HttpHeadInfo>? = null
    var headWaiter: Waiter<HttpHeadInfo>? = null
    val chunks = ArrayDeque<ByteArray>()
    var chunkWaiter: Waiter<ByteArray?>? = null
    var done: Boolean = false
    var error: Http.Error? = null
    var readInFlight: Boolean = false
    var fileDone: Long? = null
    var fileWaiter: Waiter<Long>? = null
}

internal data class WsOpenedInfo(val protocol: String, val headers: List<Http.Header>)

internal class WsSocketState(val callId: Long) {
    var opened: Result<WsOpenedInfo>? = null
    var openWaiter: Waiter<WsOpenedInfo>? = null
    val messages = ArrayDeque<Socket.Message>()
    var recvWaiter: Waiter<Socket.Message?>? = null
    var readCreditsOut: Int = 0
    var readWindow: Int = 1
    var receivedSinceGrant: Int = 0
    var nextSeq: Long = 0L
    val pendingSends = LinkedHashMap<Long, Int>()
    var pendingSendBytes: Int = 0
    val sendWaiters = ArrayList<Waiter<Unit>>()
    var sendError: Socket.Error? = null
    var closeSent: Boolean = false
    var closed: Socket.CloseInfo? = null
    val closeWaiters = ArrayList<Waiter<Socket.CloseInfo>>()
    var failed: Socket.Error? = null
}

private class TransferSubState {
    val queue = ArrayDeque<Http.TransferEvent>()
    var waiter: Waiter<Http.TransferEvent?>? = null
}

internal class NetRuntime(private val rt: Runtime) {
    private val httpStreams = LinkedHashMap<Long, HttpStreamState>()
    private val sockets = LinkedHashMap<Long, WsSocketState>()
    private var nextSocketId: Long = 0L
    private var nextTransferSubId: Long = 0L
    private val transferSubs = LinkedHashMap<Long, TransferSubState>()

    // --- Streaming HTTP & File Responses ---

    suspend fun httpOpenStream(callId: Long, request: Http.Request): Http.StreamReply {
        rt.ensureTurnThread()
        rt.checkNotCancelled(callId)
        val (reqId, st) = startHttpOpen(
            callId = callId,
            request = request,
            responseSpec = Value.List(listOf(Value.Number(Abi.HTTP_RESPONSE_STREAM.toDouble()))),
        )
        val head = awaitHttpHead(callId, reqId, st)
        return Http.StreamReply(rt, rt.shared, reqId, head.status, head.headers)
    }

    suspend fun httpSaveToFile(callId: Long, request: Http.Request, path: String): Http.FileReply {
        rt.ensureTurnThread()
        rt.checkNotCancelled(callId)
        val (reqId, st) = startHttpOpen(
            callId = callId,
            request = request,
            responseSpec = Value.List(
                listOf(Value.Number(Abi.HTTP_RESPONSE_FILE.toDouble()), Value.Text(path))
            ),
        )
        val head = awaitHttpHead(callId, reqId, st)
        val written = awaitHttpFileDone(callId, reqId, st)
        return Http.FileReply(head.status, head.headers, written)
    }

    private fun startHttpOpen(
        callId: Long,
        request: Http.Request,
        responseSpec: Value,
    ): Pair<Long, HttpStreamState> {
        val rootId = rt.rootCallIdOf(callId)
        val reqId = rt.allocRequestId()
        var uploadState: UploadChannelState? = null
        var inlineBody: ByteArray? = null
        val bodySpec: Value = when (val src = request.bodySource) {
            HttpBodySource.None -> Value.List(listOf(Value.Number(Abi.HTTP_BODY_NONE.toDouble())))
            is HttpBodySource.Bytes -> {
                inlineBody = src.bytes
                Value.List(listOf(Value.Number(Abi.HTTP_BODY_BYTES.toDouble()), Value.Number(0.0)))
            }
            is HttpBodySource.Stream -> {
                val up = src.stream.state
                if (up.requestId != null) {
                    throw Http.Error(Http.ErrorKind.INVALID_INPUT, "bodyStream was already attached to a request")
                }
                up.requestId = reqId
                uploadState = up
                val lenVal = src.stream.length?.let { Value.some(Value.Number(it.toDouble())) } ?: Value.none
                Value.List(listOf(Value.Number(Abi.HTTP_BODY_STREAM.toDouble()), lenVal))
            }
            is HttpBodySource.File -> Value.List(
                listOf(
                    Value.Number(Abi.HTTP_BODY_FILE.toDouble()),
                    Value.Text(src.path),
                    src.offset?.let { Value.some(Value.Number(it.toDouble())) } ?: Value.none,
                    src.length?.let { Value.some(Value.Number(it.toDouble())) } ?: Value.none,
                )
            )
        }
        val encodedTimeout = when (val t = request.timeout) {
            Http.Timeout.Idle -> Value.none
            Http.Timeout.None -> Value.some(Value.Number(0.0))
            is Http.Timeout.Milliseconds -> Value.some(Value.Number(t.ms.toDouble()))
        }
        val st = HttpStreamState(rootId, request.progressHandler, uploadState)
        httpStreams[reqId] = st
        rt.enqueueWork(
            WorkItem(
                call = rootId,
                request = reqId,
                fields = mutableListOf(
                    Value.Number(Abi.WORK_HTTP_OPEN.toDouble()),
                    Value.Number(rootId.toDouble()),
                    Value.Number(reqId.toDouble()),
                    Value.Text(request.method),
                    Value.Text(request.url),
                    encodeExactHeaders(request.headers),
                    bodySpec,
                    responseSpec,
                    encodedTimeout,
                    Value.Bool(request.progressHandler != null),
                ),
                body = inlineBody,
                httpOpenBody = inlineBody != null,
            )
        )
        if (uploadState != null && uploadState.closed && !uploadState.eofSent) {
            uploadState.eofSent = true
            emitHttpBodyChunk(reqId, null, eof = true)
        }
        return Pair(reqId, st)
    }

    private suspend fun awaitHttpHead(
        callId: Long,
        reqId: Long,
        st: HttpStreamState,
    ): HttpHeadInfo {
        st.head?.let { return it.getOrThrow() }
        st.error?.let { throw it }
        val waiter = Waiter<HttpHeadInfo>()
        st.headWaiter = waiter
        return try {
            rt.awaitWaiter(callId, waiter) {
                rt.shared.scheduleHttpCancel(reqId)
            }
        } catch (t: Throwable) {
            if (st.headWaiter === waiter) st.headWaiter = null
            cancelHttpOnTurnThread(reqId)
            throw t
        }
    }

    private suspend fun awaitHttpFileDone(
        callId: Long,
        reqId: Long,
        st: HttpStreamState,
    ): Long {
        st.fileDone?.let { return it }
        st.error?.let { throw it }
        val waiter = Waiter<Long>()
        st.fileWaiter = waiter
        return try {
            rt.awaitWaiter(callId, waiter) {
                rt.shared.scheduleHttpCancel(reqId)
            }
        } catch (t: Throwable) {
            if (st.fileWaiter === waiter) st.fileWaiter = null
            cancelHttpOnTurnThread(reqId)
            throw t
        }
    }

    suspend fun httpNextChunk(callId: Long, reqId: Long): ByteArray? {
        rt.ensureTurnThread()
        val st = httpStreams[reqId]
        if (st == null) {
            return null
        }
        if (st.chunks.isNotEmpty()) {
            return st.chunks.removeFirst()
        }
        st.error?.let { throw it }
        if (st.done) return null
        rt.checkNotCancelled(callId)
        if (!st.readInFlight) {
            st.readInFlight = true
            emitHttpRead(reqId)
        }
        val waiter = Waiter<ByteArray?>()
        st.chunkWaiter = waiter
        return try {
            rt.awaitWaiter(callId, waiter) {
                rt.shared.scheduleHttpCancel(reqId)
            }
        } finally {
            if (st.chunkWaiter === waiter) st.chunkWaiter = null
        }
    }

    suspend fun httpSendBody(callId: Long, up: UploadChannelState, data: ByteArray) {
        rt.ensureTurnThread()
        rt.checkNotCancelled(callId)
        var offset = 0
        while (offset < data.size) {
            up.failed?.let { throw it }
            if (up.closed || up.eofSent) {
                throw Http.Error(Http.ErrorKind.INVALID_INPUT, "upload body stream is closed")
            }
            val reqId = up.requestId
            if (reqId == null || up.wantBytes <= 0L) {
                val waiter = Waiter<Unit>()
                up.wantWaiter = waiter
                try {
                    rt.awaitWaiter(callId, waiter)
                } finally {
                    if (up.wantWaiter === waiter) up.wantWaiter = null
                }
                continue
            }
            val avail = minOf(up.wantBytes, HTTP_UPLOAD_CHUNK_BYTES.toLong()).toInt().coerceAtLeast(1)
            val take = minOf(avail, data.size - offset)
            val chunk = if (offset == 0 && take == data.size) {
                data
            } else {
                data.copyOfRange(offset, offset + take)
            }
            up.wantBytes = (up.wantBytes - take.toLong()).coerceAtLeast(0L)
            emitHttpBodyChunk(reqId, chunk, eof = false)
            offset += take
        }
    }

    private fun emitHttpRead(reqId: Long) {
        rt.enqueueWork(
            WorkItem(
                call = Abi.SESSION,
                request = null,
                fields = mutableListOf(
                    Value.Number(Abi.WORK_HTTP_READ.toDouble()),
                    Value.Number(reqId.toDouble()),
                ),
            )
        )
    }

    private fun emitHttpBodyChunk(reqId: Long, chunk: ByteArray?, eof: Boolean) {
        rt.enqueueWork(
            WorkItem(
                call = Abi.SESSION,
                request = reqId,
                fields = mutableListOf(
                    Value.Number(Abi.WORK_HTTP_BODY_CHUNK.toDouble()),
                    Value.Number(reqId.toDouble()),
                    Value.none,
                    Value.Bool(eof),
                ),
                body = chunk,
                viewIndex = 2,
            )
        )
    }

    fun cancelHttpOnTurnThread(reqId: Long) {
        val st = httpStreams.remove(reqId) ?: return
        val err = Http.Error(Http.ErrorKind.CANCELLED, "HTTP stream cancelled")
        if (st.error == null) st.error = err
        st.done = true
        st.headWaiter?.resolve(Result.failure(err))
        st.headWaiter = null
        st.chunkWaiter?.resolve(Result.failure(err))
        st.chunkWaiter = null
        st.fileWaiter?.resolve(Result.failure(err))
        st.fileWaiter = null
        st.upload?.let { up ->
            if (up.failed == null) up.failed = err
            up.wantWaiter?.resolve(Result.failure(err))
            up.wantWaiter = null
        }
        rt.enqueueWork(
            WorkItem(
                call = Abi.SESSION,
                request = null,
                fields = mutableListOf(
                    Value.Number(Abi.WORK_HTTP_CANCEL.toDouble()),
                    Value.Number(reqId.toDouble()),
                ),
            )
        )
    }

    fun sendBodyEofOnTurnThread(up: UploadChannelState) {
        val reqId = up.requestId ?: return
        if (up.eofSent || !httpStreams.containsKey(reqId)) return
        up.eofSent = true
        emitHttpBodyChunk(reqId, null, eof = true)
    }

    // --- Background Transfers ---

    suspend fun transferOp(callId: Long, action: Int, transferId: String, extra: Value): Value {
        rt.ensureTurnThread()
        rt.checkNotCancelled(callId)
        val rootId = rt.rootCallIdOf(callId)
        val number = rt.allocRequestId()
        val waiter = Waiter<Value>()
        rt.services.registerSlot(number, ServiceSlot.Transfer(rootId, waiter))
        rt.enqueueWork(
            WorkItem(
                call = rootId,
                request = number,
                fields = mutableListOf(
                    Value.Number(Abi.WORK_TRANSFER.toDouble()),
                    Value.Number(rootId.toDouble()),
                    Value.Number(number.toDouble()),
                    Value.Number(action.toDouble()),
                    Value.Text(transferId),
                    extra,
                ),
            )
        )
        return rt.awaitWaiter(callId, waiter)
    }

    fun subscribeTransfers(): Long {
        val subId = ++nextTransferSubId
        transferSubs[subId] = TransferSubState()
        return subId
    }

    fun unsubscribeTransferOnTurnThread(subId: Long) {
        val sub = transferSubs.remove(subId) ?: return
        sub.waiter?.resolve(Result.success(null))
        sub.waiter = null
    }

    suspend fun nextTransferEvent(callId: Long, subId: Long): Http.TransferEvent? {
        rt.ensureTurnThread()
        val sub = transferSubs[subId] ?: return null
        if (sub.queue.isNotEmpty()) return sub.queue.removeFirst()
        if (rt.isCancelled(callId)) return null
        val waiter = Waiter<Http.TransferEvent?>()
        sub.waiter = waiter
        return try {
            rt.awaitWaiter(callId, waiter) {
                waiter.resolve(Result.success(null))
            }
        } catch (_: CallCancelledException) {
            null
        } finally {
            if (transferSubs[subId]?.waiter === waiter) {
                transferSubs[subId]?.waiter = null
            }
        }
    }

    // --- WebSockets ---

    suspend fun wsConnect(
        callId: Long,
        url: String,
        headers: List<Http.Header>,
        protocols: List<String>,
    ): Socket {
        rt.ensureTurnThread()
        rt.checkNotCancelled(callId)
        val rootId = rt.rootCallIdOf(callId)
        val sid = ++nextSocketId
        val st = WsSocketState(rootId)
        sockets[sid] = st
        rt.enqueueWork(
            WorkItem(
                call = rootId,
                request = sid,
                fields = mutableListOf(
                    Value.Number(Abi.WORK_WS_CONNECT.toDouble()),
                    Value.Number(rootId.toDouble()),
                    Value.Number(sid.toDouble()),
                    Value.Text(url),
                    encodeExactHeaders(headers),
                    Value.List(protocols.map { Value.Text(it) }),
                ),
            )
        )
        val opened = if (st.opened != null) {
            st.opened!!.getOrThrow()
        } else {
            val waiter = Waiter<WsOpenedInfo>()
            st.openWaiter = waiter
            try {
                rt.awaitWaiter(callId, waiter) {
                    rt.shared.scheduleWsClose(sid)
                }
            } catch (t: Throwable) {
                if (st.openWaiter === waiter) st.openWaiter = null
                closeWsOnTurnThread(sid)
                throw t
            }
        }
        return Socket(rt, rt.shared, sid, opened.protocol, opened.headers, st)
    }

    suspend fun wsSend(
        callId: Long,
        sid: Long,
        st: WsSocketState,
        kind: Int,
        payload: ByteArray,
    ) {
        rt.ensureTurnThread()
        rt.checkNotCancelled(callId)
        while (true) {
            st.failed?.let { throw it }
            st.sendError?.let { throw it }
            if (st.closed != null || st.closeSent) {
                throw Socket.Error(Http.ErrorKind.NO_CONNECTION, "WebSocket is closed")
            }
            val withinFrames = st.pendingSends.size < WS_MAX_IN_FLIGHT_FRAMES
            val withinBytes = st.pendingSends.isEmpty() ||
                st.pendingSendBytes + payload.size <= WS_MAX_IN_FLIGHT_BYTES
            if (withinFrames && withinBytes) break
            val waiter = Waiter<Unit>()
            st.sendWaiters.add(waiter)
            try {
                rt.awaitWaiter(callId, waiter)
            } finally {
                st.sendWaiters.remove(waiter)
            }
        }
        val seq = ++st.nextSeq
        st.pendingSends[seq] = payload.size
        st.pendingSendBytes += payload.size
        rt.enqueueWork(
            WorkItem(
                call = Abi.SESSION,
                request = sid,
                fields = mutableListOf(
                    Value.Number(Abi.WORK_WS_SEND.toDouble()),
                    Value.Number(sid.toDouble()),
                    Value.Number(seq.toDouble()),
                    Value.Number(kind.toDouble()),
                    Value.none,
                ),
                body = if (payload.isEmpty()) null else payload,
                viewIndex = 4,
            )
        )
    }

    suspend fun wsFlush(callId: Long, st: WsSocketState) {
        rt.ensureTurnThread()
        rt.checkNotCancelled(callId)
        while (st.pendingSends.isNotEmpty()) {
            st.failed?.let { throw it }
            st.sendError?.let { throw it }
            if (st.closed != null) {
                throw Socket.Error(Http.ErrorKind.NO_CONNECTION, "WebSocket closed while flushing")
            }
            val waiter = Waiter<Unit>()
            st.sendWaiters.add(waiter)
            try {
                rt.awaitWaiter(callId, waiter)
            } finally {
                st.sendWaiters.remove(waiter)
            }
        }
        st.sendError?.let { throw it }
    }

    suspend fun wsRecv(callId: Long, sid: Long, st: WsSocketState): Socket.Message? {
        rt.ensureTurnThread()
        if (st.messages.isNotEmpty()) {
            val msg = st.messages.removeFirst()
            maybeGrantWsCredits(sid, st)
            return msg
        }
        st.failed?.let { throw it }
        if (st.closed != null) return null
        rt.checkNotCancelled(callId)
        if (st.readCreditsOut == 0) {
            val grant = st.readWindow.coerceIn(1, WS_MAX_READ_CREDITS)
            st.readCreditsOut += grant
            st.receivedSinceGrant = 0
            emitWsRead(sid, grant)
        }
        val waiter = Waiter<Socket.Message?>()
        st.recvWaiter = waiter
        return try {
            rt.awaitWaiter(callId, waiter)
        } finally {
            if (st.recvWaiter === waiter) st.recvWaiter = null
        }
    }

    private fun maybeGrantWsCredits(sid: Long, st: WsSocketState) {
        if (st.closed != null || st.failed != null) return
        if (st.messages.isEmpty() && st.readCreditsOut == 0) {
            if (st.receivedSinceGrant >= st.readWindow && st.readWindow < WS_MAX_READ_CREDITS) {
                st.readWindow = (st.readWindow * 2).coerceAtMost(WS_MAX_READ_CREDITS)
            }
            val grant = st.readWindow.coerceIn(1, WS_MAX_READ_CREDITS)
            st.readCreditsOut += grant
            st.receivedSinceGrant = 0
            emitWsRead(sid, grant)
        }
    }

    suspend fun wsClose(
        callId: Long,
        sid: Long,
        st: WsSocketState,
        code: Int,
        reason: String,
    ): Socket.CloseInfo {
        rt.ensureTurnThread()
        st.closed?.let { return it }
        st.failed?.let { throw it }
        rt.checkNotCancelled(callId)
        emitWsClose(sid, st, code, reason)
        val waiter = Waiter<Socket.CloseInfo>()
        st.closeWaiters.add(waiter)
        return try {
            rt.awaitWaiter(callId, waiter)
        } finally {
            st.closeWaiters.remove(waiter)
        }
    }

    fun closeWsOnTurnThread(sid: Long) {
        val st = sockets[sid] ?: return
        emitWsClose(sid, st, 1000, "")
    }

    private fun emitWsRead(sid: Long, credits: Int) {
        rt.enqueueWork(
            WorkItem(
                call = Abi.SESSION,
                request = null,
                fields = mutableListOf(
                    Value.Number(Abi.WORK_WS_READ.toDouble()),
                    Value.Number(sid.toDouble()),
                    Value.Number(credits.toDouble()),
                ),
            )
        )
    }

    private fun emitWsClose(sid: Long, st: WsSocketState, code: Int, reason: String) {
        if (st.closeSent) return
        st.closeSent = true
        rt.enqueueWork(
            WorkItem(
                call = Abi.SESSION,
                request = null,
                fields = mutableListOf(
                    Value.Number(Abi.WORK_WS_CLOSE.toDouble()),
                    Value.Number(sid.toDouble()),
                    Value.Number(code.toDouble()),
                    Value.Text(reason),
                ),
            )
        )
    }

    // --- Cleanup, Wasm Refusals, and Event Dispatch ---

    fun flushDeferredCleanups() {
        if (!rt.shared.hasDeferredCleanups()) return
        for (reqId in rt.shared.drainCancelledHttp()) {
            cancelHttpOnTurnThread(reqId)
        }
        for (up in rt.shared.drainHttpBodyEofs()) {
            sendBodyEofOnTurnThread(up)
        }
        for (sid in rt.shared.drainClosedSockets()) {
            closeWsOnTurnThread(sid)
        }
        for (subId in rt.shared.drainUnsubscribedTransfers()) {
            unsubscribeTransferOnTurnThread(subId)
        }
    }

    fun refuseWork(item: WorkItem, why: String): Boolean {
        val kind = item.fields.firstOrNull()?.wholeInt ?: return false
        val req = item.request ?: return false
        return when (kind) {
            Abi.WORK_HTTP_OPEN, Abi.WORK_HTTP_BODY_CHUNK -> {
                val st = httpStreams.remove(req) ?: return false
                val err = Http.Error(Http.ErrorKind.OTHER, why)
                if (st.error == null) st.error = err
                st.done = true
                st.headWaiter?.resolve(Result.failure(err))
                st.headWaiter = null
                st.chunkWaiter?.resolve(Result.failure(err))
                st.chunkWaiter = null
                st.fileWaiter?.resolve(Result.failure(err))
                st.fileWaiter = null
                st.upload?.let { up ->
                    if (up.failed == null) up.failed = err
                    up.wantWaiter?.resolve(Result.failure(err))
                    up.wantWaiter = null
                }
                true
            }
            Abi.WORK_WS_CONNECT, Abi.WORK_WS_SEND -> {
                val st = sockets.remove(req) ?: return false
                val err = Socket.Error(Http.ErrorKind.OTHER, why)
                if (st.failed == null) st.failed = err
                st.openWaiter?.resolve(Result.failure(err))
                st.openWaiter = null
                st.recvWaiter?.resolve(Result.failure(err))
                st.recvWaiter = null
                val sw = st.sendWaiters.toList()
                st.sendWaiters.clear()
                for (w in sw) w.resolve(Result.failure(err))
                val cw = st.closeWaiters.toList()
                st.closeWaiters.clear()
                for (w in cw) w.resolve(Result.failure(err))
                true
            }
            else -> false
        }
    }

    fun dropCall(callId: Long) {
        val httpErr = Http.Error(Http.ErrorKind.CANCELLED, "the call was dropped")
        val hIter = httpStreams.entries.iterator()
        while (hIter.hasNext()) {
            val e = hIter.next()
            if (e.value.callId == callId) {
                val reqId = e.key
                val st = e.value
                hIter.remove()
                if (st.error == null) st.error = httpErr
                st.done = true
                st.headWaiter?.resolve(Result.failure(httpErr))
                st.headWaiter = null
                st.chunkWaiter?.resolve(Result.failure(httpErr))
                st.chunkWaiter = null
                st.fileWaiter?.resolve(Result.failure(httpErr))
                st.fileWaiter = null
                st.upload?.let { up ->
                    if (up.failed == null) up.failed = httpErr
                    up.wantWaiter?.resolve(Result.failure(httpErr))
                    up.wantWaiter = null
                }
                rt.enqueueWork(
                    WorkItem(
                        call = Abi.SESSION,
                        request = null,
                        fields = mutableListOf(
                            Value.Number(Abi.WORK_HTTP_CANCEL.toDouble()),
                            Value.Number(reqId.toDouble()),
                        ),
                    )
                )
            }
        }
        val wsErr = Socket.Error(Http.ErrorKind.CANCELLED, "the call was dropped")
        val wIter = sockets.entries.iterator()
        while (wIter.hasNext()) {
            val e = wIter.next()
            if (e.value.callId == callId) {
                val sid = e.key
                val st = e.value
                wIter.remove()
                emitWsClose(sid, st, 1000, "")
                if (st.failed == null) st.failed = wsErr
                st.openWaiter?.resolve(Result.failure(wsErr))
                st.openWaiter = null
                st.recvWaiter?.resolve(Result.failure(wsErr))
                st.recvWaiter = null
                val sw = st.sendWaiters.toList()
                st.sendWaiters.clear()
                for (w in sw) w.resolve(Result.failure(wsErr))
                val cw = st.closeWaiters.toList()
                st.closeWaiters.clear()
                for (w in cw) w.resolve(Result.failure(wsErr))
            }
        }
    }

    fun clearOnClose() {
        val cancelErr = CallCancelledException()
        for (st in httpStreams.values.toList()) {
            st.done = true
            st.headWaiter?.resolve(Result.failure(cancelErr))
            st.chunkWaiter?.resolve(Result.failure(cancelErr))
            st.fileWaiter?.resolve(Result.failure(cancelErr))
            st.upload?.wantWaiter?.resolve(Result.failure(cancelErr))
        }
        httpStreams.clear()
        for (st in sockets.values.toList()) {
            st.openWaiter?.resolve(Result.failure(cancelErr))
            st.recvWaiter?.resolve(Result.failure(cancelErr))
            for (w in st.sendWaiters) w.resolve(Result.failure(cancelErr))
            for (w in st.closeWaiters) w.resolve(Result.failure(cancelErr))
        }
        sockets.clear()
        for (sub in transferSubs.values.toList()) {
            sub.waiter?.resolve(Result.success(null))
        }
        transferSubs.clear()
    }

    fun hearNet(kind: Int, fields: List<Value>, views: List<IncomingView>): Boolean = when (kind) {
        Abi.EVENT_HTTP_HEAD -> {
            if (fields.size != 4) return false
            val req = fields[1].whole ?: return false
            val status = fields[2].wholeInt ?: return false
            if (status < 0 || status > 0xffff) return false
            val headers = decodeExactHeaders(fields[3]) ?: return false
            val st = httpStreams[req]
            if (st != null) {
                val info = HttpHeadInfo(status, headers)
                val w = st.headWaiter
                if (w != null) {
                    st.headWaiter = null
                    if (!w.resolve(Result.success(info))) st.head = Result.success(info)
                } else {
                    st.head = Result.success(info)
                }
            }
            true
        }
        Abi.EVENT_HTTP_CHUNK -> {
            if (fields.size != 4) return false
            val req = fields[1].whole ?: return false
            val optPlace = fields[2] as? Value.Option ?: return false
            val done = fields[3].bool ?: return false
            var bytes: ByteArray? = null
            if (optPlace.value != null) {
                val place = optPlace.value.wholeInt ?: return false
                if (place < 0 || place >= views.size) return false
                val view = views[place]
                bytes = view.raw.copyAll(view.handle, view.length) ?: return false
            }
            val st = if (done) httpStreams.remove(req) else httpStreams[req]
            if (st != null) {
                st.readInFlight = false
                if (bytes != null && bytes.isNotEmpty()) {
                    st.chunks.addLast(bytes)
                }
                if (done) st.done = true
                val w = st.chunkWaiter
                if (w != null) {
                    if (st.chunks.isNotEmpty()) {
                        val next = st.chunks.removeFirst()
                        st.chunkWaiter = null
                        if (!w.resolve(Result.success(next))) {
                            st.chunks.addFirst(next)
                        }
                    } else if (st.done) {
                        st.chunkWaiter = null
                        w.resolve(Result.success(null))
                    } else {
                        st.readInFlight = true
                        emitHttpRead(req)
                    }
                }
            }
            true
        }
        Abi.EVENT_HTTP_BODY_WANT -> {
            if (fields.size != 3) return false
            val req = fields[1].whole ?: return false
            val maxBytes = fields[2].whole ?: return false
            val up = httpStreams[req]?.upload
            if (up != null) {
                up.wantBytes += maxBytes
                val w = up.wantWaiter
                up.wantWaiter = null
                w?.resolve(Result.success(Unit))
            }
            true
        }
        Abi.EVENT_HTTP_FILE_DONE -> {
            if (fields.size != 3) return false
            val req = fields[1].whole ?: return false
            val written = fields[2].whole ?: return false
            val st = httpStreams.remove(req)
            if (st != null) {
                st.fileDone = written
                st.done = true
                val w = st.fileWaiter
                st.fileWaiter = null
                w?.resolve(Result.success(written))
            }
            true
        }
        Abi.EVENT_HTTP_PROGRESS -> {
            if (fields.size != 5) return false
            val req = fields[1].whole ?: return false
            val dir = fields[2].whole ?: return false
            val done = fields[3].whole ?: return false
            val totalOpt = fields[4] as? Value.Option ?: return false
            val total = if (totalOpt.value != null) {
                totalOpt.value.whole ?: return false
            } else {
                null
            }
            httpStreams[req]?.progress?.invoke(Http.Progress(dir == 0L, done, total))
            true
        }
        Abi.EVENT_HTTP_FAILED -> {
            if (fields.size != 4) return false
            val req = fields[1].whole ?: return false
            val kindCode = fields[2].wholeInt ?: return false
            val reason = fields[3].text ?: return false
            val err = Http.Error.fromWire(kindCode, reason)
            val st = httpStreams.remove(req)
            if (st != null) {
                if (st.head == null) st.head = Result.failure(err)
                if (st.error == null) st.error = err
                st.done = true
                st.headWaiter?.resolve(Result.failure(err))
                st.headWaiter = null
                st.chunkWaiter?.resolve(Result.failure(err))
                st.chunkWaiter = null
                st.fileWaiter?.resolve(Result.failure(err))
                st.fileWaiter = null
                st.upload?.let { up ->
                    if (up.failed == null) up.failed = err
                    up.wantWaiter?.resolve(Result.failure(err))
                    up.wantWaiter = null
                }
            }
            true
        }
        Abi.EVENT_TRANSFER_RESULT -> {
            if (fields.size != 6) return false
            val req = fields[1].whole ?: return false
            val ok = fields[2].bool ?: return false
            val code = fields[4].text ?: return false
            val msg = fields[5].text ?: return false
            val slot = rt.services.takeSlot(req)
            if (slot != null) {
                if (slot is ServiceSlot.Transfer) {
                    val res = if (ok) Result.success(fields[3]) else Result.failure(ExactError(code, msg))
                    slot.waiter.resolve(res)
                } else {
                    slot.fail(ExactError("E_PROTOCOL", "mismatched service reply"))
                }
            }
            true
        }
        Abi.EVENT_TRANSFER_EVENT -> {
            if (fields.size != 9) return false
            val tid = fields[1].text ?: return false
            val evKind = fields[2].wholeInt ?: return false
            val bytesDone = fields[3].whole ?: return false
            val totalOpt = fields[4] as? Value.Option ?: return false
            val bytesTotal = if (totalOpt.value != null) totalOpt.value.whole ?: return false else null
            val statusOpt = fields[5] as? Value.Option ?: return false
            val status = if (statusOpt.value != null) statusOpt.value.wholeInt ?: return false else null
            val errOpt = fields[6] as? Value.Option ?: return false
            val errMsg = if (errOpt.value != null) errOpt.value.text ?: return false else null
            val headers = decodeExactHeaders(fields[7]) ?: return false
            val bodyOpt = fields[8] as? Value.Option ?: return false
            val body = if (bodyOpt.value != null) {
                val b64 = bodyOpt.value.text ?: return false
                decodeExactBase64(b64) ?: return false
            } else {
                null
            }
            val ev = Http.TransferEvent.fromWire(
                tid, evKind, bytesDone, bytesTotal, status, errMsg, headers, body
            )
            if (ev != null) {
                for (sub in transferSubs.values) {
                    val w = sub.waiter
                    if (w != null) {
                        sub.waiter = null
                        if (!w.resolve(Result.success(ev))) sub.queue.addLast(ev)
                    } else {
                        sub.queue.addLast(ev)
                    }
                }
            }
            true
        }
        Abi.EVENT_WS_OPENED -> {
            if (fields.size != 4) return false
            val sid = fields[1].whole ?: return false
            val proto = fields[2].text ?: return false
            val headers = decodeExactHeaders(fields[3]) ?: return false
            val st = sockets[sid]
            if (st != null) {
                val info = WsOpenedInfo(proto, headers)
                val w = st.openWaiter
                if (w != null) {
                    st.openWaiter = null
                    if (!w.resolve(Result.success(info))) st.opened = Result.success(info)
                } else {
                    st.opened = Result.success(info)
                }
            }
            true
        }
        Abi.EVENT_WS_MESSAGE -> {
            if (fields.size != 4) return false
            val sid = fields[1].whole ?: return false
            val msgKind = fields[2].wholeInt ?: return false
            val optPlace = fields[3] as? Value.Option ?: return false
            val payload: ByteArray = if (optPlace.value != null) {
                val place = optPlace.value.wholeInt ?: return false
                if (place < 0 || place >= views.size) return false
                val view = views[place]
                view.raw.copyAll(view.handle, view.length) ?: return false
            } else {
                ByteArray(0)
            }
            val st = sockets[sid]
            if (st != null) {
                if (st.readCreditsOut > 0) st.readCreditsOut--
                st.receivedSinceGrant++
                val parsed: Result<Socket.Message> = when (msgKind) {
                    Abi.WS_TEXT -> try {
                        Result.success(Socket.Message.Text(payload.decodeToString(throwOnInvalidSequence = true)))
                    } catch (_: Exception) {
                        Result.failure(Socket.Error(Http.ErrorKind.PROTOCOL, "WebSocket text frame is not valid UTF-8"))
                    }
                    Abi.WS_BINARY -> Result.success(Socket.Message.Binary(payload))
                    Abi.WS_PING -> Result.success(Socket.Message.Ping(payload))
                    Abi.WS_PONG -> Result.success(Socket.Message.Pong(payload))
                    else -> return false
                }
                parsed.fold(
                    onSuccess = { msg ->
                        val w = st.recvWaiter
                        if (w != null) {
                            st.recvWaiter = null
                            if (!w.resolve(Result.success(msg))) {
                                st.messages.addLast(msg)
                            }
                        } else {
                            st.messages.addLast(msg)
                        }
                    },
                    onFailure = { err ->
                        val wsErr = err as Socket.Error
                        sockets.remove(sid)
                        emitWsClose(sid, st, 1007, "invalid UTF-8")
                        if (st.failed == null) st.failed = wsErr
                        st.recvWaiter?.resolve(Result.failure(wsErr))
                        st.recvWaiter = null
                        val sw = st.sendWaiters.toList()
                        st.sendWaiters.clear()
                        for (w in sw) w.resolve(Result.failure(wsErr))
                        val cw = st.closeWaiters.toList()
                        st.closeWaiters.clear()
                        for (w in cw) w.resolve(Result.failure(wsErr))
                    },
                )
            }
            true
        }
        Abi.EVENT_WS_SENT -> {
            if (fields.size != 5) return false
            val sid = fields[1].whole ?: return false
            val seq = fields[2].whole ?: return false
            val ok = fields[3].bool ?: return false
            val reason = fields[4].text ?: return false
            val st = sockets[sid]
            if (st != null) {
                val len = st.pendingSends.remove(seq)
                if (len != null) {
                    st.pendingSendBytes = (st.pendingSendBytes - len).coerceAtLeast(0)
                }
                if (!ok && st.sendError == null) {
                    st.sendError = Socket.Error(Http.ErrorKind.NO_CONNECTION, reason)
                }
                val waiters = st.sendWaiters.toList()
                st.sendWaiters.clear()
                for (w in waiters) w.resolve(Result.success(Unit))
            }
            true
        }
        Abi.EVENT_WS_CLOSED -> {
            if (fields.size != 5) return false
            val sid = fields[1].whole ?: return false
            val code = fields[2].wholeInt ?: return false
            if (code < 0 || code > 0xffff) return false
            val reason = fields[3].text ?: return false
            val clean = fields[4].bool ?: return false
            val st = sockets.remove(sid)
            if (st != null) {
                val info = Socket.CloseInfo(code, reason, clean)
                if (st.opened == null) {
                    val openErr = Socket.Error(
                        Http.ErrorKind.NO_CONNECTION,
                        "WebSocket closed before opening ($code: $reason)",
                    )
                    st.opened = Result.failure(openErr)
                    st.openWaiter?.resolve(Result.failure(openErr))
                    st.openWaiter = null
                }
                st.closed = info
                st.recvWaiter?.resolve(Result.success(null))
                st.recvWaiter = null
                val sw = st.sendWaiters.toList()
                st.sendWaiters.clear()
                for (w in sw) w.resolve(Result.success(Unit))
                val cw = st.closeWaiters.toList()
                st.closeWaiters.clear()
                for (w in cw) w.resolve(Result.success(info))
            }
            true
        }
        Abi.EVENT_WS_FAILED -> {
            if (fields.size != 6) return false
            val sid = fields[1].whole ?: return false
            val kindCode = fields[2].wholeInt ?: return false
            val reason = fields[3].text ?: return false
            val statusOpt = fields[4] as? Value.Option ?: return false
            val status = if (statusOpt.value != null) statusOpt.value.wholeInt ?: return false else null
            val headers = decodeExactHeaders(fields[5]) ?: return false
            val err = Socket.Error.fromWire(kindCode, reason, status, headers)
            val st = sockets.remove(sid)
            if (st != null) {
                if (st.opened == null) st.opened = Result.failure(err)
                if (st.failed == null) st.failed = err
                st.openWaiter?.resolve(Result.failure(err))
                st.openWaiter = null
                st.recvWaiter?.resolve(Result.failure(err))
                st.recvWaiter = null
                val sw = st.sendWaiters.toList()
                st.sendWaiters.clear()
                for (w in sw) w.resolve(Result.failure(err))
                val cw = st.closeWaiters.toList()
                st.closeWaiters.clear()
                for (w in cw) w.resolve(Result.failure(err))
            }
            true
        }
        else -> false
    }
}
