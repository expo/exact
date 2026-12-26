package exact.android

import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration

/**
 * Gives a drag to the canvas when the page cannot scroll that way. A frame as tall as its
 * document would otherwise hold every drag that starts on it.
 */
internal class FrameDrag(private val canvas: ExactCanvasView, private val page: View, private val id: Int) {
    private val origin = IntArray(2)
    private var down: MotionEvent? = null
        set(value) {
            field?.recycle()
            field = value
        }
    private var handed = false

    fun dispatch(event: MotionEvent, toPage: (MotionEvent) -> Boolean): Boolean {
        val start = down
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                down = MotionEvent.obtain(event)
                handed = false
            }
            // A pinch and a hold belong to the page.
            MotionEvent.ACTION_POINTER_DOWN -> down = null
            MotionEvent.ACTION_MOVE -> if (start != null) {
                val dx = event.rawX - start.rawX
                val dy = event.rawY - start.rawY
                if (event.eventTime - event.downTime >= ViewConfiguration.getLongPressTimeout()) {
                    down = null
                } else if (ExactCanvasView.exceededTouchSlop(dx, dy, canvas.touchSlop.toFloat())) {
                    if (!pageScrolls(dx, dy) && appScrolls(start, dx, dy) && toCanvas(start)) {
                        handed = true
                        event.dispatchCancel { toPage(it) }
                    }
                    down = null
                }
            }
        }
        val handled = if (handed) toCanvas(event) else toPage(event)
        if (event.actionMasked == MotionEvent.ACTION_UP || event.actionMasked == MotionEvent.ACTION_CANCEL) {
            down = null
            handed = false
        }
        return handled
    }

    private fun pageScrolls(dx: Float, dy: Float) =
        if (horizontalDrag(dx, dy)) page.canScrollHorizontally(if (dx < 0f) 1 else -1)
        else page.canScrollVertically(if (dy < 0f) 1 else -1)

    private fun appScrolls(start: MotionEvent, dx: Float, dy: Float) = onCanvas(start) {
        val axis = if (horizontalDrag(dx, dy)) ExactCanvasView.SCROLL_AXIS_X else ExactCanvasView.SCROLL_AXIS_Y
        canvas.hitTest(it.x / canvas.density, it.y / canvas.density).choose(canvas.scene, dx, dy).axis == axis
    }

    private fun toCanvas(event: MotionEvent) =
        onCanvas(event) { canvas.dispatchNativeViewHandoffTouch(id, it) }

    // The frame moves under the finger while the canvas scrolls, so its own coordinates do not serve.
    private inline fun onCanvas(event: MotionEvent, use: (MotionEvent) -> Boolean): Boolean {
        canvas.getLocationOnScreen(origin)
        val mapped = MotionEvent.obtain(event)
        return try {
            mapped.setLocation(event.rawX - origin[0], event.rawY - origin[1])
            use(mapped)
        } finally {
            mapped.recycle()
        }
    }
}
