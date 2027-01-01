package exact.modules.exact_clipboard

import android.content.Context
import android.graphics.Bitmap
import exact.android.ExactCallFailure
import exact.android.ExactModuleContext
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.io.InputStream
import java.nio.ByteBuffer
import java.nio.file.Files
import java.nio.file.LinkOption

private val PNG = byteArrayOf(0x89.toByte(), 'P'.code.toByte(), 'N'.code.toByte(), 'G'.code.toByte())

/** Copies a file of the app or a picture of its package. Only a PNG reaches the clipboard. */
internal suspend fun writeImage(context: ExactModuleContext, source: String) {
    val app = checkNotNull(context.androidContext) { "The call has ended" }.applicationContext
    val png = try {
        val bytes = open(app, source).use(::readPicture)
        val bitmap = decodePicture(bytes)
        try {
            // A bitmap can change the pixels, so a PNG that is already upright keeps its own.
            if (bytes.copyOf(PNG.size).contentEquals(PNG) && !hasExif(bytes)) bytes else encode(bitmap)
        } finally {
            bitmap.recycle()
        }
    } catch (_: OutOfMemoryError) {
        throw tooLarge()
    }
    try {
        writePng(context, png)
    } catch (refusal: ExactCallFailure) {
        throw if (refusal.code == "INVALID_PNG") ExactCallFailure("INVALID_IMAGE", refusal.reason) else refusal
    }
}

private fun open(app: Context, source: String): InputStream {
    try {
        if (source.startsWith("app:/")) {
            val path = AppFiles.forApp(app.filesDir, app.cacheDir).path(source)
            if (path != null) return Files.newInputStream(path, LinkOption.NOFOLLOW_LINKS)
        } else {
            // `image src` takes the same spellings.
            val name = source.replace(Regex("^(\\./)+"), "")
            if (name.startsWith("assets/") && name.split('/').none { it.isEmpty() || it.startsWith('.') }) {
                return app.assets.open("app_$name")
            }
        }
    } catch (_: IOException) {
        // The app has no such file.
    }
    throw ExactCallFailure("UNREADABLE_SOURCE", "The source names no picture that the app holds")
}

/** Whether a PNG has EXIF data, which can turn it. */
private fun hasExif(png: ByteArray): Boolean {
    val chunks = ByteBuffer.wrap(png)
    var at = 8L
    while (at + 8 <= png.size) {
        if (chunks.getInt(at.toInt() + 4) == 0x65584966) return true
        at += (chunks.getInt(at.toInt()).toLong() and 0xffffffffL) + 12
    }
    return false
}

private fun encode(bitmap: Bitmap): ByteArray =
    ByteArrayOutputStream().also { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }.toByteArray()
