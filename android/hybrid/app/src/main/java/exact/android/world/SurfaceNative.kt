package exact.android

import android.graphics.Canvas
import android.graphics.Rect

internal object SurfaceNative {
    /** The mounted surfaces, or null when they are as in the last answer. */
    @JvmStatic external fun takeShown(session: Long): ByteArray?

    /** Whether the page has the canvas, and so heard the text. */
    @JvmStatic external fun report(
        session: Long,
        node: Int,
        generation: Int,
        failed: Boolean,
        text: String,
        nowMs: Long,
    ): Boolean
}

abstract class SurfaceCanvas(context: android.content.Context) : KeyCanvas(context) {
    private val window = Rect()

    internal fun surfaceWindow(left: Int, top: Int, right: Int, bottom: Int) {
        if (window.left == left && window.top == top && window.right == right && window.bottom == bottom) return
        window.set(left, top, right, bottom)
        invalidate()
    }

    override fun draw(canvas: Canvas) {
        if (isOverSurface) {
            val page = this as ExactCanvasView
            val save = canvas.save()
            canvas.clipOutRect(window)
            canvas.drawColor(page.primitives.themeState.surfaceArgb(page.isDarkMode))
            canvas.restoreToCount(save)
        }
        super.draw(canvas)
    }

    /** Whether the surface behind this canvas has presented its first frame. */
    var isOverSurface = false
        set(value) {
            field = value
            invalidate()
        }
}
