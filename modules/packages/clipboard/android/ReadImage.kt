package exact.modules.exact_clipboard

import android.app.Activity
import android.content.ClipboardManager
import android.content.Context
import android.graphics.Bitmap
import android.net.Uri
import exact.android.ExactCallFailure
import exact.android.ExactModuleContext
import java.io.IOException
import java.nio.file.Files
import java.nio.file.Path
import java.nio.file.StandardOpenOption.CREATE_NEW
import java.util.UUID
import java.util.concurrent.atomic.AtomicReference
import kotlin.coroutines.suspendCoroutine

private fun unavailable() = ExactCallFailure("UNAVAILABLE", "The clipboard picture is unavailable")
private fun denied() = ExactCallFailure("PermissionDenied", "A paste needs window focus and read access")

private fun focused(context: ExactModuleContext): Activity? =
    (context.androidContext as? Activity)?.takeIf { context.resumed && it.hasWindowFocus() }

/** The host runs the press on the main thread. Only a content URI can supply a picture. */
internal suspend fun readImage(context: ExactModuleContext): ClipboardImage {
    val activity = focused(context) ?: throw denied()
    val clip = try {
        activity.getSystemService(ClipboardManager::class.java).primaryClip
    } catch (_: SecurityException) {
        throw denied()
    }
    val empty = ClipboardImage(null, null, null, null)
    if (clip == null || !clip.description.hasMimeType("image/*")) return empty
    val uri = (0 until clip.itemCount).firstNotNullOfOrNull { index ->
        clip.getItemAt(index).uri?.takeIf { it.scheme == "content" }
    } ?: return empty
    return context.service(PastedPictures::class.java) { PastedPictures() }.read(context, activity.applicationContext, uri)
}

private typealias Saved = Pair<Path, ClipboardImage>
private typealias Delivery = (Result<Saved>) -> Unit

private class PastedPictures : AutoCloseable {
    private val files = mutableListOf<Path>()
    private var busy = false
    private var closed = false

    // A provider can block even in openFile. Bound the wait and the number of stranded workers.
    suspend fun read(context: ExactModuleContext, app: Context, uri: Uri): ClipboardImage {
        if (busy) throw unavailable()
        busy = true
        return suspendCoroutine { reply ->
            // Drop the activity and continuation even if the provider never returns.
            val pending = AtomicReference<Delivery>()
            val deadline = context.after(1500.0) {
                pending.getAndSet(null)?.invoke(Result.failure(unavailable()))
            }
            pending.set { result ->
                deadline.stop()
                if (closed) {
                    result.getOrNull()?.first?.toFile()?.delete()
                } else if (result.isSuccess && focused(context) == null) {
                    result.getOrNull()?.first?.toFile()?.delete()
                    reply.resumeWith(Result.failure(denied()))
                } else {
                    reply.resumeWith(result.map { (path, image) ->
                        files.add(path)
                        image
                    })
                }
            }
            context.onStop { pending.set(null) }
            if (pending.get() == null) {
                busy = false
                return@suspendCoroutine
            }
            Thread {
                val result = runCatching { load(app, uri, pending) }
                app.mainExecutor.execute {
                    busy = false
                    val deliver = pending.getAndSet(null)
                    if (deliver == null) result.getOrNull()?.first?.toFile()?.delete()
                    else deliver(result)
                }
            }.start()
        }
    }

    private fun load(app: Context, uri: Uri, pending: AtomicReference<Delivery>): Saved {
        try {
            val source = app.contentResolver.openAssetFileDescriptor(uri, "r") ?: throw unavailable()
            val bytes = source.use {
                if (it.length > MAX_PICTURE_BYTES) throw tooLarge()
                if (pending.get() == null) throw unavailable()
                it.createInputStream().use(::readPicture)
            }
            if (pending.get() == null) throw unavailable()
            val bitmap = decodePicture(bytes)
            try {
                return save(app, bitmap)
            } finally {
                bitmap.recycle()
            }
        } catch (_: SecurityException) {
            throw denied()
        } catch (_: IOException) {
            throw unavailable()
        } catch (_: OutOfMemoryError) {
            throw tooLarge()
        }
    }

    private fun save(app: Context, bitmap: Bitmap): Saved {
        // FilePicker removes copies without the current process prefix.
        val url = "app:/tmp/picked/${android.os.Process.myPid()}-${UUID.randomUUID()}.png"
        val failure = ExactCallFailure("SAVE_FAILED", "Cannot save the pasted picture")
        val path = AppFiles.forApp(app.filesDir, app.cacheDir).target(url) ?: throw failure
        var created = false
        var keep = false
        try {
            Files.newOutputStream(path, CREATE_NEW).use {
                created = true
                if (!bitmap.compress(Bitmap.CompressFormat.PNG, 100, it)) throw failure
            }
            if (Files.size(path) > MAX_PICTURE_BYTES) throw tooLarge()
            val image = ClipboardImage(
                path = url,
                type = "image/png",
                width = bitmap.width.toDouble(),
                height = bitmap.height.toDouble(),
            )
            keep = true
            return path to image
        } catch (_: IOException) {
            throw failure
        } finally {
            if (created && !keep) path.toFile().delete()
        }
    }

    override fun close() {
        closed = true
        files.forEach { it.toFile().delete() }
        files.clear()
    }
}
