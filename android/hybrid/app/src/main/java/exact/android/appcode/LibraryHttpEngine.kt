package exact.android

import android.content.Context
import android.net.http.HttpEngine
import android.net.http.HttpException
import android.net.http.UploadDataProvider
import android.net.http.UploadDataSink
import android.net.http.UrlRequest
import android.net.http.UrlResponseInfo
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.nio.ByteBuffer
import java.nio.charset.StandardCharsets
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
 * Isolated `android.net.http.HttpEngine` pool (HTTP/3 + HTTP/2 multiplexing + Brotli, zero APK
 * bytes) for one opened compiled app library on API 34+ / API 31-33 S-ext >= 7 (LLP 1279, P12).
 *
 * Kept in its own class so API 29-30 ART verification never resolves `android.net.http.*`.
 * Redirects are never followed by `HttpEngine`; `onRedirectReceived` captures the 3xx response and
 * cancels so Rust's `services/http` checks grants, strips cross-origin credentials, and drives the
 * next hop on this same pool.
 */
internal class PlatformLibraryHttpEngine(
    appContext: Context,
    private val poolCtx: Long,
    private val onComplete: LibraryHttpComplete,
    private val onRelease: LibraryHttpRelease,
    private val idleTimeoutMs: Long = LIBRARY_HTTP_DEFAULT_IDLE_MS,
) : LibraryHttpPool {
    private class ActiveRequest(val id: Long) {
        val cancelled = AtomicBoolean(false)
        val timedOut = AtomicBoolean(false)
        val finished = AtomicBoolean(false)
        val request = AtomicReference<UrlRequest?>(null)
        val timer = AtomicReference<ScheduledFuture<*>?>(null)
        @Volatile var lastActivityNs: Long = System.nanoTime()
        @Volatile var redirectStatus: Int = 0
        @Volatile var redirectHeaders: ByteArray? = null

        fun cancelTimer() {
            timer.getAndSet(null)?.cancel(false)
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

    private val scheduler: ScheduledExecutorService = Executors.newSingleThreadScheduledExecutor { r ->
        Thread(r, "ExactLibHttpTimer").apply { isDaemon = true }
    }

    private val refs = AtomicInteger(1)
    private val closed = AtomicBoolean(false)
    private val active = ConcurrentHashMap<Long, ActiveRequest>()
    private val readBufPool = ConcurrentLinkedQueue<ByteBuffer>()
    private val readBufPoolSize = AtomicInteger(0)

    private fun borrowReadBuf(): ByteBuffer {
        val reused = readBufPool.poll()
        if (reused != null) {
            readBufPoolSize.decrementAndGet()
            reused.clear()
            return reused
        }
        return ByteBuffer.allocateDirect(16 * 1024)
    }

    private fun returnReadBuf(buf: ByteBuffer) {
        if (!closed.get() && readBufPoolSize.incrementAndGet() <= 64) {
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
            scheduler.shutdownNow()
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
        try {
            val future = scheduler.schedule(
                {
                    if (!entry.finished.get() && !entry.cancelled.get() && entry.timedOut.compareAndSet(false, true)) {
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
        try {
            val future = scheduler.schedule(
                {
                    if (entry.finished.get() || entry.cancelled.get() || closed.get()) return@schedule
                    val idleMs = (System.nanoTime() - entry.lastActivityNs) / 1_000_000L
                    val remaining = idleTimeoutMs - idleMs
                    if (remaining > 1L) {
                        armIdleTimer(entry, remaining)
                    } else if (entry.timedOut.compareAndSet(false, true)) {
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
        body: ByteBuffer,
        timeoutKind: Int,
        timeoutMs: Long,
        writes: Boolean,
    ) {
        val parsed = decodeLibraryHead(head)
        val bodyBytes = copyByteBuffer(body)
        if (!acquireRef()) return
        if (parsed == null) {
            try {
                deliverFailure(id, "malformed HTTP request")
            } finally {
                releaseRef()
            }
            return
        }

        val entry = ActiveRequest(id)
        active[id] = entry
        var firstChunk: ByteArray? = null
        var out: ByteArrayOutputStream? = null
        val readBuf = borrowReadBuf()
        val isIdle = timeoutKind == 0

        fun finishTerminal(block: () -> Unit) {
            if (!entry.finished.compareAndSet(false, true)) return
            entry.cancelTimer()
            active.remove(id, entry)
            returnReadBuf(readBuf)
            try {
                if (!entry.cancelled.get() && !closed.get()) {
                    block()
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
                entry.redirectStatus = info.httpStatusCode
                entry.redirectHeaders = encodeLibraryHeaderEntries(info.headers.asList)
                request.cancel()
            }

            override fun onResponseStarted(request: UrlRequest, info: UrlResponseInfo) {
                if (isIdle) entry.lastActivityNs = System.nanoTime()
                readBuf.clear()
                request.read(readBuf)
            }

            override fun onReadCompleted(
                request: UrlRequest,
                info: UrlResponseInfo,
                byteBuffer: ByteBuffer,
            ) {
                if (isIdle) entry.lastActivityNs = System.nanoTime()
                byteBuffer.flip()
                val n = byteBuffer.remaining()
                if (n > 0) {
                    val tmp = ByteArray(n)
                    byteBuffer.get(tmp)
                    val stream = out
                    if (stream != null) {
                        stream.write(tmp)
                    } else if (firstChunk == null) {
                        firstChunk = tmp
                    } else {
                        val combined = ByteArrayOutputStream(firstChunk!!.size + n)
                        combined.write(firstChunk!!)
                        combined.write(tmp)
                        firstChunk = null
                        out = combined
                    }
                }
                byteBuffer.clear()
                request.read(byteBuffer)
            }

            override fun onSucceeded(request: UrlRequest, info: UrlResponseInfo) {
                finishTerminal {
                    val bodyOut = out?.toByteArray() ?: firstChunk ?: ByteArray(0)
                    onComplete(
                        poolCtx,
                        id,
                        true,
                        info.httpStatusCode,
                        encodeLibraryHeaderEntries(info.headers.asList),
                        bodyOut,
                    )
                }
            }

            override fun onFailed(
                request: UrlRequest,
                info: UrlResponseInfo?,
                error: HttpException,
            ) {
                finishTerminal {
                    val msg = if (entry.timedOut.get()) {
                        "The request timed out."
                    } else {
                        error.message ?: "HTTP request failed"
                    }
                    deliverFailure(id, msg)
                }
            }

            override fun onCanceled(request: UrlRequest, info: UrlResponseInfo?) {
                finishTerminal {
                    val rStatus = entry.redirectStatus
                    if (rStatus != 0) {
                        onComplete(
                            poolCtx,
                            id,
                            true,
                            rStatus,
                            entry.redirectHeaders ?: ByteArray(0),
                            ByteArray(0),
                        )
                    } else if (entry.timedOut.get()) {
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
            // Attach a one-shot upload provider for every write, including bodyless writes
            // (`POST`, `PUT`, `PATCH`, `DELETE` with empty body). `HttpEngine` skips `rewind()`
            // for bodyless requests and 0-length fixed uploads and would silently retry them on a
            // server-closed connection; a chunked 0-byte provider forces `rewind()` and aborts any
            // retry before a second request is sent.
            if (bodyBytes.isNotEmpty() || writes) {
                if (!hasContentType) {
                    builder.addHeader("Content-Type", "application/octet-stream")
                }
                builder.setUploadDataProvider(
                    OneShotUploadProvider(bodyBytes, writes) {
                        if (isIdle) entry.lastActivityNs = System.nanoTime()
                    },
                    callbackExecutor,
                )
            }

            val req = builder.build()
            entry.request.set(req)
            if (entry.cancelled.get() || closed.get()) {
                active.remove(id, entry)
                returnReadBuf(readBuf)
                releaseRef()
                return
            }
            when (timeoutKind) {
                0 -> armIdleTimer(entry, idleTimeoutMs)
                2 -> armTotalTimer(entry, timeoutMs.coerceAtLeast(1L))
            }
            req.start()
        } catch (t: Throwable) {
            finishTerminal {
                deliverFailure(id, t.message ?: "HTTP request refused")
            }
        }
    }

    private fun deliverFailure(id: Long, message: String) {
        onComplete(poolCtx, id, false, 0, null, message.toByteArray(StandardCharsets.UTF_8))
    }

    override fun cancel(id: Long) {
        val entry = active.remove(id) ?: return
        entry.cancelled.set(true)
        entry.cancelTimer()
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
