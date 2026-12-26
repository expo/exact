package exact.android.images

import android.graphics.Bitmap
import android.graphics.ImageDecoder

/**
 * Choose the size to decode at before [shrunk] averages the rest.
 *
 * ImageDecoder reaches a target size by leaving out rows and columns, so a thin line can vanish from a thumbnail.
 * WebP averages to any size, and JPEG does so in steps of 2, 4 and 8. Decode other images whole while they have at
 * most [pixels] pixels.
 */
internal fun ImageDecoder.shrinkTo(info: ImageDecoder.ImageInfo, width: Int, height: Int, pixels: Int) {
    if (info.mimeType == "image/webp") return setTargetSize(width, height)
    val from = info.size
    val most = minOf(from.width / width, from.height / height)
    val step = if (info.mimeType == "image/jpeg") Integer.highestOneBit(most.coerceIn(1, 8)) else 1
    var sample = step
    while (sample + step <= most && (from.width / sample).toLong() * (from.height / sample) > pixels) sample += step
    setTargetSampleSize(sample)
}

/** Halve each side while it is at least twice the size, so that every pixel counts, then scale to the size. */
internal fun Bitmap.shrunk(width: Int, height: Int): Bitmap {
    var image = this
    fun scale(w: Int, h: Int) {
        val next = Bitmap.createScaledBitmap(image, w, h, true)
        if (next !== image) image.recycle()
        image = next
    }
    fun half(from: Int, to: Int) = if (from >= 2 * to) from / 2 else from
    while (image.width >= 2 * width || image.height >= 2 * height) {
        scale(half(image.width, width), half(image.height, height))
    }
    scale(width, height)
    return image
}
