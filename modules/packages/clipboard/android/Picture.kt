package exact.modules.exact_clipboard

import android.graphics.Bitmap
import android.graphics.ColorSpace
import android.graphics.ImageDecoder
import exact.android.ExactCallFailure
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.io.InputStream
import java.nio.ByteBuffer

internal const val MAX_PICTURE_BYTES = 64 shl 20
private const val MAX_PIXELS = 64_000_000L

internal fun tooLarge() =
    ExactCallFailure("PAYLOAD_TOO_LARGE", "A copied picture has at most 64 MiB and 64 million pixels")

private fun checkSize(width: Int, height: Int) {
    if (width.toLong() * height > MAX_PIXELS) throw tooLarge()
}

internal fun readPicture(input: InputStream): ByteArray {
    val out = ByteArrayOutputStream()
    val part = ByteArray(64 shl 10)
    while (true) {
        val count = input.read(part)
        if (count < 0) return out.toByteArray()
        if (out.size() + count > MAX_PICTURE_BYTES) throw tooLarge()
        out.write(part, 0, count)
    }
}

/** Decodes upright, as the file's EXIF orientation says, and in sRGB, since a PNG keeps no color profile here. */
internal fun decodePicture(bytes: ByteArray): Bitmap = try {
    ImageDecoder.decodeBitmap(ImageDecoder.createSource(ByteBuffer.wrap(bytes))) { decoder, info, _ ->
        checkSize(info.size.width, info.size.height)
        decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
        decoder.setTargetColorSpace(ColorSpace.get(ColorSpace.Named.SRGB))
    }
} catch (_: IOException) {
    throw ExactCallFailure("INVALID_IMAGE", "Android cannot decode the picture")
}
