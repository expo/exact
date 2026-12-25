package exact.android

import android.graphics.Bitmap
import android.graphics.Bitmap.CompressFormat
import android.graphics.Color
import android.graphics.ImageDecoder
import exact.android.images.shrinkTo
import exact.android.images.shrunk
import java.io.ByteArrayOutputStream
import java.nio.ByteBuffer

/** A thumbnail keeps a line that is one pixel wide in the file, however the format gets to a smaller size. */
internal fun checkThinLines() {
    for ((format, side) in listOf(CompressFormat.PNG to 600, CompressFormat.JPEG to 1000, CompressFormat.WEBP to 600)) {
        val picture = Bitmap.createBitmap(side, side, Bitmap.Config.ARGB_8888)
        picture.eraseColor(Color.WHITE)
        for (y in 0 until side) picture.setPixel(301, y, Color.BLACK)
        val file = ByteArrayOutputStream().also { picture.compress(format, 100, it) }.toByteArray()
        val thumbnail = ImageDecoder.decodeBitmap(ImageDecoder.createSource(ByteBuffer.wrap(file))) { decoder, info, _ ->
            decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
            decoder.shrinkTo(info, 96, 96, 1 shl 20)
        }.shrunk(96, 96)
        check(thumbnail.width == 96 && thumbnail.height == 96)
        val ink = (0 until 96).sumOf { 255 - Color.green(thumbnail.getPixel(it, 48)) }
        val whole = 255 * 96 / side
        check(ink in whole / 2..whole * 3 / 2) { "The line holds $ink of $whole in a $format thumbnail" }
    }
}
