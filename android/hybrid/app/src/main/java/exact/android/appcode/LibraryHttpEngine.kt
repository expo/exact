package exact.android

import android.content.Context
import android.net.http.HttpEngine
import android.net.http.HttpException
import android.net.http.UploadDataProvider
import android.net.http.UploadDataSink
import android.net.http.UrlRequest
import android.net.http.UrlResponseInfo
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.io.RandomAccessFile
import java.nio.ByteBuffer
import java.nio.channels.FileChannel
import java.nio.charset.StandardCharsets
import java.util.ArrayDeque
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.ConcurrentLinkedQueue
import java.util.concurrent.Executors
import java.util.concurrent.RejectedExecutionException
import java.util.concurrent.ScheduledExecutorService
import java.util.concurrent.ScheduledFuture
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicReference

/**
 * Isolated streaming `android.net.http.HttpEngine` pool (HTTP/3 + HTTP/2 multiplexing + Brotli +
 * full-duplex streaming uploads/downloads + zero-copy file transfers, zero APK bytes) for one
 * opened compiled app library on API 34+ / API 31-33 S-ext >= 7 (LLP 1279, step 2 & step 5b, P12).
 *
 * Kept in its own class so API 29-30 ART verification never resolves `android.net.http.*`.
 * Redirects are never followed by `HttpEngine`; `onRedirectReceived` captures the 3xx response and
 * cancels so Rust's `services/http` checks grants, strips cross-origin credentials, and drives the
 * next hop on this same pool.
 */
internal class PlatformLibraryHttpEngine(
    appContext: Context,
    private val poolCtx: Long,
    private val onEvent: LibraryHttpEvent,
    private val onRelease: LibraryHttpRelease,
    private val onProtocol: ((origin: String, protocol: String) -> Unit)? = null,
    private val idleTimeoutMs: Long = LIBRARY_HTTP_DEFAULT_IDLE_MS,
) : LibraryHttpPool {
    private class ActiveRequest(
        val id: Long,
        val origin: String,
        val destFile: File?,
        val streamUpload: StreamingUploadProvider?,
    ) {
        val cancelled = AtomicBoolean(false)
        val timedOut = AtomicBoolean(false)
        val finished = AtomicBoolean(false)
        val request = AtomicReference<UrlRequest?>(null)
        val timer = AtomicReference<ScheduledFuture<*>?>(null)
        val readLock = Any()
        var readBuf: ByteBuffer? = null
        var waitingForRead = false
        var pendingCredits = 0
        var stagedFile: File? = null
        var fileOut: FileOutputStream? = null
        var bytesWritten = 0L
        var expectedUncompressedLen = -1L
        var bytesRead = 0L
        var finalChunk: ByteArray? = null
        @Volatile var lastActivityNs: Long = System.nanoTime()
        @Volatile var redirectStatus: Int = 0
        @Volatile var redirectHeaders: ByteArray? = null

        fun cancelTimer() {
            timer.getAndSet(null)?.cancel(false)
        }

        fun closeStaged(delete: Boolean) {
            runCatching { fileOut?.close() }
            fileOut = null
            if (delete) {
                runCatching { stagedFile?.delete() }
                stagedFile = null
            }
        }
    }

    private val engine: HttpEngine = HttpEngine.Builder(appContext)
        .setEnableHttp2(true)
        .setEnableQuic(true)
        .setEnableBrotli(true)
        .setEnableHttpCache(HttpEngine.Builder.HTTP_CACHE_DISABLED, 0L)
        .build()

    private val callbackExecutor = Executors.newFixedThreadPool(2) { r ->
        Thread(r, "ExactLibHttpCb").apply { isDaemon = true }
    }

    private val schedulerLock = Any()
    @Volatile private var scheduler: ScheduledExecutorService? = null

    private val refs = AtomicInteger(1)
    private val closed = AtomicBoolean(false)
    private val active = ConcurrentHashMap<Long, ActiveRequest>()
    private val readBufPool = ConcurrentLinkedQueue<ByteBuffer>()
    private val readBufPoolSize = AtomicInteger(0)

    private fun getScheduler(): ScheduledExecutorService? {
        scheduler?.let { return it }
        synchronized(schedulerLock) {
            if (closed.get()) return null
            scheduler?.let { return it }
            val created = Executors.newSingleThreadScheduledExecutor { r ->
                Thread(r, "ExactLibHttpTimer").apply { isDaemon = true }
            }
            scheduler = created
            return created
        }
    }

    private fun borrowReadBuf(): ByteBuffer {
        val reused = readBufPool.poll()
        if (reused != null) {
            readBufPoolSize.decrementAndGet()
            reused.clear()
            return reused
        }
        return ByteBuffer.allocateDirect(64 * 1024)
    }

    private fun returnReadBuf(buf: ByteBuffer) {
        if (!closed.get() && readBufPoolSize.incrementAndGet() <= 32) {
            buf.clear()
            readBufPool.offer(buf)
        } else {
            readBufPoolSize.decrementAndGet()
        }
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
            readBufPool.clear()
            synchronized(schedulerLock) {
                scheduler?.shutdownNow()
                scheduler = null
            }
            callbackExecutor.shutdownNow()
            // `HttpEngine.shutdown()` cannot run inside a callback thread; finish asynchronously.
            val shutdownThread = Thread({
                try {
                    engine.shutdown()
                } catch (_: Throwable) {
                }
                onRelease(poolCtx)
            }, "ExactLibHttpClose")
            shutdownThread.isDaemon = true
            shutdownThread.start()
        }
    }

    private fun armTotalTimer(entry: ActiveRequest, delayMs: Long) {
        entry.cancelTimer()
        if (delayMs <= 0L || entry.finished.get() || entry.cancelled.get() || closed.get()) return
        val sched = getScheduler() ?: return
        try {
            val future = sched.schedule(
                {
                    if (!entry.finished.get() && !entry.cancelled.get() && entry.timedOut.compareAndSet(false, true)) {
                        entry.streamUpload?.abort()
                        runCatching { entry.request.get()?.cancel() }
                    }
                },
                delayMs,
                TimeUnit.MILLISECONDS,
            )
            entry.timer.set(future)
        } catch (_: RejectedExecutionException) {
        }
    }

    private fun armIdleTimer(entry: ActiveRequest, delayMs: Long) {
        entry.cancelTimer()
        if (delayMs <= 0L || entry.finished.get() || entry.cancelled.get() || closed.get()) return
        val sched = getScheduler() ?: return
        try {
            val future = sched.schedule(
                {
                    if (entry.finished.get() || entry.cancelled.get() || closed.get()) return@schedule
                    val idleMs = (System.nanoTime() - entry.lastActivityNs) / 1_000_000L
                    val remaining = idleTimeoutMs - idleMs
                    if (remaining > 1L) {
                        armIdleTimer(entry, remaining)
                    } else if (entry.timedOut.compareAndSet(false, true)) {
                        entry.streamUpload?.abort()
                        runCatching { entry.request.get()?.cancel() }
                    }
                },
                delayMs,
                TimeUnit.MILLISECONDS,
            )
            entry.timer.set(future)
        } catch (_: RejectedExecutionException) {
        }
    }

    override fun start(
        id: Long,
        head: ByteBuffer,
        bodyKind: Int,
        body: ByteBuffer,
        bodyOffset: Long,
        bodyLength: Long,
        destKind: Int,
        destPath: ByteBuffer,
        timeoutKind: Int,
        timeoutMs: Long,
        writes: Boolean,
    ) {
        val parsed = decodeLibraryHead(head)
        val bodyBytes = if (bodyKind == LIB_HTTP_BODY_BYTES || bodyKind == LIB_HTTP_BODY_FILE) {
            copyByteBuffer(body)
        } else {
            ByteArray(0)
        }
        val destPathStr = if (destKind == LIB_HTTP_DEST_FILE) {
            String(copyByteBuffer(destPath), StandardCharsets.UTF_8)
        } else {
            ""
        }
        if (!acquireRef()) return
        if (parsed == null) {
            try {
                deliverFailure(id, "malformed HTTP request")
            } finally {
                releaseRef()
            }
            return
        }
        val destFile = if (destKind == LIB_HTTP_DEST_FILE) {
            if (destPathStr.isEmpty()) {
                try {
                    deliverFailure(id, "missing download file path")
                } finally {
                    releaseRef()
                }
                return
            }
            File(destPathStr)
        } else {
            null
        }
        val origin = originKeyOf(parsed.url)
        val isIdle = timeoutKind == 0
        var streamProvider: StreamingUploadProvider? = null
        var fileProvider: FileUploadProvider? = null

        val entry = ActiveRequest(
            id = id,
            origin = origin,
            destFile = destFile,
            streamUpload = null,
        )
        if (bodyKind == LIB_HTTP_BODY_STREAM) {
            streamProvider = StreamingUploadProvider(
                knownLength = bodyLength,
                onWant = { want ->
                    if (!entry.cancelled.get() && !entry.finished.get() && !closed.get()) {
                        onEvent(poolCtx, id, LIB_HTTP_EV_BODY_WANT, 0, null, want)
                    }
                },
                onProgress = {
                    if (isIdle) entry.lastActivityNs = System.nanoTime()
                },
            )
        } else if (bodyKind == LIB_HTTP_BODY_FILE) {
            val filePath = String(bodyBytes, StandardCharsets.UTF_8)
            val file = File(filePath)
            if (!file.isFile) {
                try {
                    deliverFailure(id, "upload file does not exist: $filePath")
                } finally {
                    releaseRef()
                }
                return
            }
            try {
                fileProvider = FileUploadProvider(file, bodyOffset, bodyLength, writes) {
                    if (isIdle) entry.lastActivityNs = System.nanoTime()
                }
            } catch (t: Throwable) {
                try {
                    deliverFailure(id, t.message ?: "could not open upload file")
                } finally {
                    releaseRef()
                }
                return
            }
        }

        val liveEntry = if (streamProvider != null) {
            ActiveRequest(id, origin, destFile, streamProvider)
        } else {
            entry
        }
        active[id] = liveEntry
        val readBuf = borrowReadBuf()
        liveEntry.readBuf = readBuf

        fun finishTerminal(block: () -> Unit) {
            if (!liveEntry.finished.compareAndSet(false, true)) return
            liveEntry.cancelTimer()
            liveEntry.streamUpload?.abort()
            active.remove(id, liveEntry)
            val returnedBuf = synchronized(liveEntry.readLock) {
                liveEntry.waitingForRead = false
                val b = liveEntry.readBuf
                liveEntry.readBuf = null
                b
            }
            if (returnedBuf != null) returnReadBuf(returnedBuf)
            try {
                if (!liveEntry.cancelled.get() && !closed.get()) {
                    block()
                } else {
                    liveEntry.closeStaged(delete = true)
                }
            } finally {
                releaseRef()
            }
        }

        val callback = object : UrlRequest.Callback {
            override fun onRedirectReceived(
                request: UrlRequest,
                info: UrlResponseInfo,
                newLocationUrl: String,
            ) {
                onProtocol?.invoke(origin, info.negotiatedProtocol)
                liveEntry.redirectStatus = info.httpStatusCode
                liveEntry.redirectHeaders = encodeLibraryHeaderEntries(info.headers.asList)
                request.cancel()
            }

            override fun onResponseStarted(request: UrlRequest, info: UrlResponseInfo) {
                if (isIdle) liveEntry.lastActivityNs = System.nanoTime()
                onProtocol?.invoke(origin, info.negotiatedProtocol)
                if (liveEntry.cancelled.get() || closed.get()) {
                    request.cancel()
                    return
                }
                val headersList = info.headers.asList
                var contentLen = -1L
                var encoded = false
                for (h in headersList) {
                    if (h.key.equals("content-length", ignoreCase = true)) {
                        contentLen = h.value.trim().toLongOrNull() ?: -1L
                    } else if (h.key.equals("content-encoding", ignoreCase = true)) {
                        encoded = true
                    }
                }
                if (!encoded && contentLen >= 0L) {
                    liveEntry.expectedUncompressedLen = contentLen
                }
                if (destFile != null) {
                    try {
                        destFile.parentFile?.mkdirs()
                        val part = File(destFile.parentFile, ".${destFile.name}.exact-part-$id")
                        liveEntry.stagedFile = part
                        liveEntry.fileOut = FileOutputStream(part)
                    } catch (t: Throwable) {
                        liveEntry.closeStaged(delete = true)
                        request.cancel()
                        finishTerminal {
                            deliverFailure(id, t.message ?: "could not create download file")
                        }
                        return
                    }
                }
                onEvent(
                    poolCtx,
                    id,
                    LIB_HTTP_EV_HEAD,
                    info.httpStatusCode,
                    encodeLibraryHeaderEntries(headersList),
                    0L,
                )
                readBuf.clear()
                request.read(readBuf)
            }

            override fun onReadCompleted(
                request: UrlRequest,
                info: UrlResponseInfo,
                byteBuffer: ByteBuffer,
            ) {
                if (isIdle) liveEntry.lastActivityNs = System.nanoTime()
                if (liveEntry.cancelled.get() || closed.get()) {
                    request.cancel()
                    return
                }
                byteBuffer.flip()
                val n = byteBuffer.remaining()
                if (destFile != null) {
                    if (n > 0) {
                        try {
                            val out = liveEntry.fileOut
                                ?: throw IOException("download output stream closed")
                            val tmp = ByteArray(n)
                            byteBuffer.get(tmp)
                            out.write(tmp)
                            liveEntry.bytesWritten += n
                        } catch (t: Throwable) {
                            liveEntry.closeStaged(delete = true)
                            request.cancel()
                            finishTerminal {
                                deliverFailure(id, t.message ?: "failed writing download file")
                            }
                            return
                        }
                    }
                    byteBuffer.clear()
                    request.read(byteBuffer)
                    return
                }
                val prevFinal = liveEntry.finalChunk
                if (prevFinal != null) {
                    liveEntry.finalChunk = null
                    onEvent(poolCtx, id, LIB_HTTP_EV_CHUNK, 0, prevFinal, 0L)
                }
                if (n > 0) {
                    val chunk = ByteArray(n)
                    byteBuffer.get(chunk)
                    liveEntry.bytesRead += n
                    val atExpectedEof = liveEntry.expectedUncompressedLen >= 0L &&
                        liveEntry.bytesRead == liveEntry.expectedUncompressedLen
                    if (atExpectedEof && n <= 64 * 1024) {
                        liveEntry.finalChunk = chunk
                    } else {
                        onEvent(poolCtx, id, LIB_HTTP_EV_CHUNK, 0, chunk, 0L)
                    }
                }
                byteBuffer.clear()
                // If Content-Length is known, uncompressed, and already fully read, immediately
                // issue the final read so Cronet invokes `onSucceeded` without an extra turn.
                val atExpectedEof = liveEntry.expectedUncompressedLen >= 0L &&
                    liveEntry.bytesRead >= liveEntry.expectedUncompressedLen
                val continueNow = synchronized(liveEntry.readLock) {
                    if (liveEntry.cancelled.get() || liveEntry.finished.get() || closed.get()) {
                        false
                    } else if (atExpectedEof) {
                        true
                    } else if (liveEntry.pendingCredits > 0) {
                        liveEntry.pendingCredits -= 1
                        true
                    } else {
                        liveEntry.waitingForRead = true
                        false
                    }
                }
                if (continueNow) {
                    request.read(byteBuffer)
                }
            }

            override fun onSucceeded(request: UrlRequest, info: UrlResponseInfo) {
                finishTerminal {
                    if (destFile != null) {
                        val part = liveEntry.stagedFile
                        try {
                            liveEntry.fileOut?.flush()
                            liveEntry.fileOut?.close()
                            liveEntry.fileOut = null
                            if (part != null) {
                                if (destFile.exists()) destFile.delete()
                                if (!part.renameTo(destFile)) {
                                    part.copyTo(destFile, overwrite = true)
                                    part.delete()
                                }
                                liveEntry.stagedFile = null
                            }
                            onEvent(poolCtx, id, LIB_HTTP_EV_FILE_DONE, 0, null, liveEntry.bytesWritten)
                        } catch (t: Throwable) {
                            liveEntry.closeStaged(delete = true)
                            deliverFailure(id, t.message ?: "failed finalizing download file")
                        }
                    } else {
                        val trailing = liveEntry.finalChunk
                        liveEntry.finalChunk = null
                        onEvent(poolCtx, id, LIB_HTTP_EV_CHUNK, 0, trailing, 1L)
                    }
                }
            }

            override fun onFailed(
                request: UrlRequest,
                info: UrlResponseInfo?,
                error: HttpException,
            ) {
                finishTerminal {
                    liveEntry.closeStaged(delete = true)
                    val msg = if (liveEntry.timedOut.get()) {
                        "The request timed out."
                    } else {
                        error.message ?: "HTTP request failed"
                    }
                    deliverFailure(id, msg)
                }
            }

            override fun onCanceled(request: UrlRequest, info: UrlResponseInfo?) {
                finishTerminal {
                    liveEntry.closeStaged(delete = true)
                    val rStatus = liveEntry.redirectStatus
                    if (rStatus != 0) {
                        onEvent(
                            poolCtx,
                            id,
                            LIB_HTTP_EV_HEAD,
                            rStatus,
                            liveEntry.redirectHeaders ?: ByteArray(0),
                            0L,
                        )
                        onEvent(poolCtx, id, LIB_HTTP_EV_CHUNK, 0, null, 1L)
                    } else if (liveEntry.timedOut.get()) {
                        deliverFailure(id, "The request timed out.")
                    }
                }
            }
        }

        try {
            val builder = engine.newUrlRequestBuilder(parsed.url, callbackExecutor, callback)
                .setHttpMethod(parsed.method)
                .setPriority(UrlRequest.REQUEST_PRIORITY_MEDIUM)

            var hasContentType = false
            for ((k, v) in parsed.headers) {
                if (k.equals("content-type", ignoreCase = true)) hasContentType = true
                builder.addHeader(k, v)
            }
            when {
                streamProvider != null -> {
                    if (!hasContentType) builder.addHeader("Content-Type", "application/octet-stream")
                    builder.setUploadDataProvider(streamProvider, callbackExecutor)
                }
                fileProvider != null -> {
                    if (!hasContentType) builder.addHeader("Content-Type", "application/octet-stream")
                    builder.setUploadDataProvider(fileProvider, callbackExecutor)
                }
                bodyBytes.isNotEmpty() || writes -> {
                    // Attach a one-shot upload provider for every write, including bodyless writes
                    // so HttpEngine invokes `rewind()` and aborts retries on closed connections.
                    if (!hasContentType) builder.addHeader("Content-Type", "application/octet-stream")
                    builder.setUploadDataProvider(
                        OneShotUploadProvider(bodyBytes, writes) {
                            if (isIdle) liveEntry.lastActivityNs = System.nanoTime()
                        },
                        callbackExecutor,
                    )
                }
            }

            val req = builder.build()
            liveEntry.request.set(req)
            if (liveEntry.cancelled.get() || closed.get()) {
                active.remove(id, liveEntry)
                returnReadBuf(readBuf)
                releaseRef()
                return
            }
            when (timeoutKind) {
                0 -> armIdleTimer(liveEntry, idleTimeoutMs)
                2 -> armTotalTimer(liveEntry, timeoutMs.coerceAtLeast(1L))
            }
            req.start()
        } catch (t: Throwable) {
            finishTerminal {
                deliverFailure(id, t.message ?: "HTTP request refused")
            }
        }
    }

    override fun readNext(id: Long) {
        val entry = active[id] ?: return
        val bufToRead = synchronized(entry.readLock) {
            if (entry.cancelled.get() || entry.finished.get() || closed.get()) {
                null
            } else if (entry.waitingForRead && entry.readBuf != null) {
                entry.waitingForRead = false
                entry.readBuf
            } else {
                entry.pendingCredits += 1
                null
            }
        }
        if (bufToRead != null) {
            runCatching { entry.request.get()?.read(bufToRead) }
        }
    }

    override fun pushBody(id: Long, data: ByteBuffer, eof: Boolean) {
        val entry = active[id] ?: return
        val bytes = copyByteBuffer(data)
        entry.streamUpload?.push(bytes, eof)
    }

    private fun deliverFailure(id: Long, message: String) {
        onEvent(poolCtx, id, LIB_HTTP_EV_FAILED, 0, message.toByteArray(StandardCharsets.UTF_8), 0L)
    }

    override fun cancel(id: Long) {
        val entry = active.remove(id) ?: return
        entry.cancelled.set(true)
        entry.cancelTimer()
        entry.streamUpload?.abort()
        runCatching { entry.request.get()?.cancel() }
    }

    override fun close() {
        if (!closed.compareAndSet(false, true)) return
        val entries = ArrayList<ActiveRequest>()
        for (entry in active.values) entries.add(entry)
        active.clear()
        for (entry in entries) {
            entry.cancelled.set(true)
            entry.cancelTimer()
            entry.streamUpload?.abort()
            runCatching { entry.request.get()?.cancel() }
        }
        releaseRef()
    }
}

private class OneShotUploadProvider(
    private val bytes: ByteArray,
    private val writes: Boolean,
    private val onProgress: () -> Unit,
) : UploadDataProvider() {
    private val chunkedEmpty = writes && bytes.isEmpty()
    private var offset = 0

    override fun getLength(): Long = if (chunkedEmpty) -1L else bytes.size.toLong()

    override fun read(uploadDataSink: UploadDataSink, byteBuffer: ByteBuffer) {
        onProgress()
        if (chunkedEmpty) {
            uploadDataSink.onReadSucceeded(true)
            return
        }
        val count = minOf(byteBuffer.remaining(), bytes.size - offset)
        if (count > 0) {
            byteBuffer.put(bytes, offset, count)
            offset += count
        }
        uploadDataSink.onReadSucceeded(false)
    }

    override fun rewind(uploadDataSink: UploadDataSink) {
        if (writes) {
            uploadDataSink.onRewindError(IOException("write request cannot be retried"))
        } else {
            offset = 0
            uploadDataSink.onRewindSucceeded()
        }
    }
}

private class StreamingUploadProvider(
    private val knownLength: Long,
    private val onWant: (Long) -> Unit,
    private val onProgress: () -> Unit,
) : UploadDataProvider() {
    private val lock = Any()
    private val queue = ArrayDeque<ByteArray>()
    private var frontOffset = 0
    private var eof = false
    private var aborted = false
    private var waitingSink: UploadDataSink? = null
    private var waitingBuf: ByteBuffer? = null
    private var wantInFlight = false

    override fun getLength(): Long = if (knownLength >= 0L) knownLength else -1L

    fun push(bytes: ByteArray, isEof: Boolean) {
        var sinkToWake: UploadDataSink? = null
        var bufToWake: ByteBuffer? = null
        synchronized(lock) {
            if (aborted) return
            wantInFlight = false
            if (bytes.isNotEmpty()) queue.addLast(bytes)
            if (isEof) eof = true
            if (waitingSink != null && (queue.isNotEmpty() || eof)) {
                sinkToWake = waitingSink
                bufToWake = waitingBuf
                waitingSink = null
                waitingBuf = null
            }
        }
        val s = sinkToWake
        val b = bufToWake
        if (s != null && b != null) {
            drainInto(s, b)
        }
    }

    fun abort() {
        val sinkToFail = synchronized(lock) {
            aborted = true
            queue.clear()
            val s = waitingSink
            waitingSink = null
            waitingBuf = null
            s
        }
        if (sinkToFail != null) {
            runCatching { sinkToFail.onReadError(IOException("upload cancelled")) }
        }
    }

    override fun read(uploadDataSink: UploadDataSink, byteBuffer: ByteBuffer) {
        onProgress()
        drainInto(uploadDataSink, byteBuffer)
    }

    private fun drainInto(sink: UploadDataSink, buf: ByteBuffer) {
        var askWant = 0L
        var doneFinal = false
        var shouldComplete = false
        var failErr: IOException? = null
        synchronized(lock) {
            if (aborted) {
                failErr = IOException("upload cancelled")
            } else {
                while (buf.hasRemaining() && queue.isNotEmpty()) {
                    val head = queue.first()
                    val avail = head.size - frontOffset
                    val take = minOf(buf.remaining(), avail)
                    buf.put(head, frontOffset, take)
                    frontOffset += take
                    if (frontOffset >= head.size) {
                        queue.removeFirst()
                        frontOffset = 0
                    }
                }
                if (buf.position() > 0) {
                    shouldComplete = true
                    doneFinal = knownLength < 0L && eof && queue.isEmpty()
                } else if (eof) {
                    shouldComplete = true
                    doneFinal = knownLength < 0L
                } else {
                    waitingSink = sink
                    waitingBuf = buf
                    if (!wantInFlight) {
                        wantInFlight = true
                        askWant = buf.remaining().toLong().coerceAtLeast(16384L)
                    }
                }
            }
        }
        if (failErr != null) {
            sink.onReadError(failErr!!)
        } else if (shouldComplete) {
            sink.onReadSucceeded(doneFinal)
        } else if (askWant > 0L) {
            onWant(askWant)
        }
    }

    override fun rewind(uploadDataSink: UploadDataSink) {
        uploadDataSink.onRewindError(IOException("streaming upload cannot be rewound"))
    }
}

private class FileUploadProvider(
    file: File,
    private val offset: Long,
    length: Long,
    private val writes: Boolean,
    private val onProgress: () -> Unit,
) : UploadDataProvider() {
    private val raf = RandomAccessFile(file, "r")
    private val channel: FileChannel = raf.channel
    private val fileSize = channel.size()
    private val startPos = offset.coerceIn(0L, fileSize)
    private val totalLen = if (length >= 0L) {
        minOf(length, fileSize - startPos)
    } else {
        fileSize - startPos
    }
    private var pos = startPos
    private var remaining = totalLen

    override fun getLength(): Long = totalLen

    override fun read(uploadDataSink: UploadDataSink, byteBuffer: ByteBuffer) {
        onProgress()
        try {
            if (remaining <= 0L) {
                uploadDataSink.onReadSucceeded(false)
                return
            }
            val origLimit = byteBuffer.limit()
            val maxRead = minOf(byteBuffer.remaining().toLong(), remaining).toInt()
            byteBuffer.limit(byteBuffer.position() + maxRead)
            val n = channel.read(byteBuffer, pos)
            byteBuffer.limit(origLimit)
            if (n < 0) {
                uploadDataSink.onReadError(IOException("unexpected EOF reading upload file"))
                return
            }
            pos += n
            remaining -= n
            uploadDataSink.onReadSucceeded(false)
        } catch (t: Throwable) {
            uploadDataSink.onReadError(if (t is Exception) t else IOException(t))
        }
    }

    override fun rewind(uploadDataSink: UploadDataSink) {
        if (writes) {
            uploadDataSink.onRewindError(IOException("write request cannot be retried"))
        } else {
            pos = startPos
            remaining = totalLen
            uploadDataSink.onRewindSucceeded()
        }
    }

    override fun close() {
        runCatching { channel.close() }
        runCatching { raf.close() }
    }
}
