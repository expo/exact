package exact.local.gallery

import android.content.ContentValues
import android.graphics.ImageDecoder
import android.provider.MediaStore.Images.Media
import exact.android.ExactModuleContext
import java.io.File
import java.io.DataInputStream
import java.nio.ByteBuffer
import java.nio.channels.Channels
import java.nio.file.Files
import java.nio.file.LinkOption
import java.util.UUID
import kotlin.concurrent.thread
import kotlin.coroutines.resume
import kotlin.coroutines.suspendCoroutine

suspend fun saveImage(context: ExactModuleContext, path: String): String =
    suspendCoroutine { reply ->
        thread(name = "Save image") {
            val result = try {
                publish(context, path)
            } catch (_: SecurityException) {
                "refused"
            } catch (_: Exception) {
                "failed"
            }
            reply.resume(result)
        }
    }

private fun publish(context: ExactModuleContext, path: String): String {
    val app = context.androidContext ?: return "failed"
    if (!path.startsWith("app:/data/") || path.any { it in "%\\\u0000" }) return "failed"
    val file = File(app.filesDir.canonicalFile, path.removePrefix("app:/"))
    if (path.split('/').any { it == "" || it == "." || it == ".." } ||
        file.canonicalFile != file || !file.isFile) return "failed"
    val image = Files.newByteChannel(file.toPath(), LinkOption.NOFOLLOW_LINKS).use { channel ->
        val size = channel.size()
        if (size !in 1L..(32L shl 20)) return "failed"
        ByteArray(size.toInt()).also { DataInputStream(Channels.newInputStream(channel)).readFully(it) }
    }
    // Check the encoded image without allocating a full-size bitmap or re-encoding it.
    var mime = ""
    ImageDecoder.decodeBitmap(ImageDecoder.createSource(ByteBuffer.wrap(image))) { decoder, info, _ ->
        mime = info.mimeType
        decoder.setTargetSize(1, 1)
    }.recycle()
    val extension = when (mime) {
        "image/jpeg" -> "jpg"
        "image/png" -> "png"
        else -> return "failed"
    }

    val resolver = context.androidContext?.contentResolver ?: return "failed"
    val values = ContentValues().apply {
        put(Media.DISPLAY_NAME, "${UUID.randomUUID()}.$extension")
        put(Media.MIME_TYPE, mime)
        put(Media.IS_PENDING, 1)
    }
    val uri = resolver.insert(Media.EXTERNAL_CONTENT_URI, values) ?: return "failed"
    var published = false
    try {
        val output = resolver.openOutputStream(uri) ?: return "failed"
        output.use { it.write(image) }
        if (context.androidContext == null) return "failed"
        val ready = ContentValues().apply { put(Media.IS_PENDING, 0) }
        published = resolver.update(uri, ready, null, null) == 1
        return if (published) "saved" else "failed"
    } finally {
        if (!published) resolver.delete(uri, null, null)
    }
}
