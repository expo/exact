package exact.android

import android.graphics.Bitmap
import android.graphics.Bitmap.CompressFormat
import android.graphics.Color
import android.graphics.ImageDecoder
import exact.android.images.shrinkTo
import exact.android.images.shrunk
import java.io.ByteArrayOutputStream
import java.nio.ByteBuffer
import kotlin.math.abs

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

/** A blur turns the edge between black and white into the slope of the normal distribution, at every fit. */
internal fun checkImageBlur() {
    val picture = Bitmap.createBitmap(400, 400, Bitmap.Config.ARGB_8888)
    for (i in 0 until 400 * 400) picture.setPixel(i % 400, i / 400, if (i % 400 < 200) Color.BLACK else Color.WHITE)
    for (fit in FIT_FILL..FIT_SCALE_DOWN) for (deviation in listOf(3, 24)) {
        val drawn = if (fit == FIT_NONE) 400 else 200
        val soft = picture.copy(Bitmap.Config.ARGB_8888, false).blurred(200, 200, fit or (deviation * 16 shl 3))
        val shown = Bitmap.createScaledBitmap(soft, drawn, drawn, true)
        for ((deviations, share) in listOf(-1 to 0.16f, 0 to 0.5f, 1 to 0.84f)) {
            val x = drawn / 2 + deviations * deviation
            val got = (Color.green(shown.getPixel(x - 1, 100)) + Color.green(shown.getPixel(x, 100))) / 510f
            check(abs(got - share) < 0.03f) { "Fit $fit has $got of white at $deviations times $deviation pixels" }
        }
        check(Color.alpha(shown.getPixel(0, 0)) == 255) { "The blur left the edge of the box translucent at fit $fit" }
    }
}
