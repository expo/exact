package android.media

import android.os.Handler
import android.view.Surface
import java.nio.ByteBuffer

class ImageReader(private val width: Int, private val height: Int, private val maxImages: Int, private val format: Int) {
    companion object {
        fun newInstance(w: Int, h: Int, format: Int, count: Int) = ImageReader(w, h, count, format)
    }
    var acquired = 0
    var closed = 0
    private var listening = false
    val surface = Surface().apply {
        readerWidth = width
        reader = this@ImageReader
    }
    fun acquireLatestImage(): Image? = acquireNextImage()
    fun setOnImageAvailableListener(listener: ((ImageReader) -> Unit)?, handler: Handler?) {
        listening = listener != null
        surface.capture = { listener?.invoke(this) }
    }
    fun acquireNextImage(): Image {
        check(acquired - closed < maxImages)
        acquired++
        return Image(ByteBuffer.allocate(8).putInt(0, width).putInt(4, height)) { closed++ }
    }
    fun close() {
        check(format != android.graphics.ImageFormat.YUV_420_888 || !listening) { "Reader closed with a listener" }
    }
}

class Image(val buffer: ByteBuffer, private var release: (() -> Unit)?) : AutoCloseable {
    val planes = arrayOf(this)
    override fun close() {
        release?.invoke()
        release = null
    }
}
