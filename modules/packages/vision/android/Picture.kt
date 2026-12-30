package exact.modules.exact_vision

import android.system.Os
import android.system.OsConstants
import exact.android.ExactCallFailure
import exact.android.ExactModuleContext
import java.util.concurrent.CancellationException
import java.util.concurrent.FutureTask
import java.util.concurrent.RejectedExecutionException
import java.util.concurrent.ArrayBlockingQueue
import java.util.concurrent.ThreadPoolExecutor
import java.util.concurrent.TimeUnit
import kotlin.coroutines.suspendCoroutine
import kotlin.math.roundToInt

internal fun invalid() = ExactCallFailure("InvalidStateError", "Choose a decodable picture up to 50 MiB and 128 megapixels.")

internal fun ExactModuleContext.active() = androidContext ?: throw CancellationException()

internal fun canReadPicture(image: String, grants: List<String>) =
    ".." !in image.split('/') && grants.any { image == it || image.startsWith("$it/") }

internal fun scaled(value: Int, side: Int, limit: Int = 4096) =
    (value * minOf(1.0, limit.toDouble() / side)).roundToInt().coerceAtLeast(1)

internal fun <T> ExactModuleContext.withPicture(image: String, read: (java.io.FileDescriptor, Long) -> T): T {
    val app = active()
    if (!canReadPicture(image, readable)) {
        throw ExactCallFailure("NotAllowedError", "Grant fs.read for this picture or its folder.")
    }
    val file = AppFiles.forApp(app.filesDir, app.cacheDir).path(image)?.toFile()
        ?: throw ExactCallFailure("NotFoundError", "Choose a picture that still exists.")
    try {
        val fd = Os.open(file.path, OsConstants.O_RDONLY or OsConstants.O_NOFOLLOW, 0)
        try {
            val size = Os.fstat(fd).st_size
            if (size !in 1L..(50L shl 20)) throw invalid()
            return read(fd, size)
        } finally {
            Os.close(fd)
        }
    } catch (e: ExactCallFailure) {
        throw e
    } catch (_: Exception) {
        throw invalid()
    }
}

internal fun ExactModuleContext.reader(): PictureReader {
    active()
    return try {
        service(PictureReader::class.java) { PictureReader() }
    } catch (_: IllegalStateException) {
        throw CancellationException()
    }
}

// Serialize large decodes without holding up the session's other module calls.
internal class PictureReader : AutoCloseable {
    private val worker = ThreadPoolExecutor(0, 1, 10, TimeUnit.SECONDS, ArrayBlockingQueue(16))

    suspend fun <T> read(context: ExactModuleContext, work: () -> T): T =
        suspendCoroutine { reply ->
            val task = object : FutureTask<Result<T>>({
                runCatching(work)
            }) {
                override fun done() {
                    reply.resumeWith(if (isCancelled) Result.failure(CancellationException()) else get())
                }
            }
            try {
                worker.execute(task)
            } catch (_: RejectedExecutionException) {
                if (worker.isShutdown || context.androidContext == null) {
                    task.cancel(false)
                } else {
                    reply.resumeWith(Result.failure(ExactCallFailure("OperationError", "Too many pictures are waiting.")))
                }
                return@suspendCoroutine
            }
            context.onStop {
                worker.remove(task)
                // ML Kit owns the pixels until its task finishes. Interrupting await would
                // recycle the bitmap while the detector is still reading it.
                task.cancel(false)
            }
        }

    override fun close() = worker.shutdown()
}
