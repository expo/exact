package dev.exact.canvas

import android.graphics.RectF
import android.view.MotionEvent
import kotlin.math.abs
import kotlin.math.hypot

/**
 * Two fingers on a transform (`transformDragFor`) before anything has the touch. exact2 decides what they do itself,
 * from the positions [Fingers] sends it (`host/painted/src/presenter/contact/pinch.rs`, `transform_finger`): past the
 * slop, travel along an axis a scroller takes, with the fingers moving together, is the scroller's, and exact2 lets go
 * of the touch; any other travel or a spread is the transform's. A finger that lifts before then leaves the other to
 * decide alone, by its own travel. The reader replays the same positions in the order [Fingers] sends them, so it
 * decides as exact2 does and at the same sample.
 *
 * [scrolls] holds the axes the pair may scroll along ([SIDEWAYS], [UP_DOWN]); [slop] is in pixels.
 */
internal class Pinch(private val slop: Float, private val scrolls: Int) {
    /** exact2's first finger of the pair, then its second (-1 once one of them lifted). */
    private val ids = intArrayOf(-1, -1)
    private val xs = FloatArray(2)
    private val ys = FloatArray(2)
    private val startX = FloatArray(2)
    private val startY = FloatArray(2)
    private var anchorX = 0f
    private var anchorY = 0f
    private var anchorSpan = 0f
    private val paired get() = ids[1] >= 0

    /** Fingers [first] and [second] down at these positions make a pair. */
    fun pair(first: Int, fx: Float, fy: Float, second: Int, sx: Float, sy: Float) {
        ids[0] = first; xs[0] = fx; ys[0] = fy
        ids[1] = second; xs[1] = sx; ys[1] = sy
        for (k in 0..1) { startX[k] = xs[k]; startY[k] = ys[k] }
        anchor()
    }

    /**
     * [e], a touch event after the pair formed, where [primary] is the finger exact2 hears as the touch itself (-1
     * once it lifted): [WAITING], [SIDEWAYS] or [UP_DOWN] (the pair is that axis's scroller's), [TRANSFORM], or
     * [ENDED] (its last finger lifted undecided, which ends exact2's contact). A finger that comes down in [region]
     * while one is left pairs with it again.
     */
    fun take(e: MotionEvent, primary: Int, region: RectF): Int {
        val p = e.findPointerIndex(primary)
        when (e.actionMasked) {
            MotionEvent.ACTION_MOVE -> for (h in 0..e.historySize) {
                fun x(i: Int) = if (h < e.historySize) e.getHistoricalX(i, h) else e.getX(i)
                fun y(i: Int) = if (h < e.historySize) e.getHistoricalY(i, h) else e.getY(i)
                for (i in 0 until e.pointerCount) {
                    val id = e.getPointerId(i)
                    val k = ids.indexOf(id)
                    // A finger past exact2's first is sent only when it moved, with that first's position.
                    if (id == primary || k < 0 || xs[k] == x(i) && ys[k] == y(i)) continue
                    val r = if (p >= 0) moved(id, x(i), y(i), primary, x(p), y(p)) else moved(id, x(i), y(i))
                    if (r != WAITING) return r
                }
                if (p >= 0) moved(primary, x(p), y(p)).let { if (it != WAITING) return it }
            }
            MotionEvent.ACTION_POINTER_DOWN -> {
                // exact2 hears no third finger, and pairs no stylus.
                val i = e.actionIndex
                if (paired || !joins(e, region)) return WAITING
                if (ids[0] == primary) { xs[0] = e.getX(p); ys[0] = e.getY(p) }
                pair(ids[0], xs[0], ys[0], e.getPointerId(i), e.getX(i), e.getY(i))
            }
            MotionEvent.ACTION_POINTER_UP -> {
                val i = e.actionIndex
                val id = e.getPointerId(i)
                if (ids.indexOf(id) < 0) return WAITING
                if (id != primary) {
                    return if (p >= 0) moved(id, e.getX(i), e.getY(i), primary, e.getX(p), e.getY(p), lifted = true)
                    else moved(id, e.getX(i), e.getY(i), lifted = true)
                }
                // exact2's own finger lifts: the others are first sent where they are now.
                for (j in 0 until e.pointerCount) {
                    val k = ids.indexOf(e.getPointerId(j))
                    if (j == i || k < 0 || xs[k] == e.getX(j) && ys[k] == e.getY(j)) continue
                    val r = moved(ids[k], e.getX(j), e.getY(j), primary, e.getX(i), e.getY(i))
                    if (r != WAITING) return r
                }
                return moved(id, e.getX(i), e.getY(i), lifted = true)
            }
        }
        return WAITING
    }

    /** Finger [id] moved to ([x], [y]), or [lifted] there; [with] is exact2's first finger when its position comes
     * with the move, at ([wx], [wy]). */
    private fun moved(id: Int, x: Float, y: Float, with: Int = -1, wx: Float = 0f, wy: Float = 0f, lifted: Boolean = false): Int {
        val k = ids.indexOf(id)
        if (k < 0) return WAITING
        val still = paired && at(0) && at(1)
        ids.indexOf(with).takeIf { with >= 0 && it >= 0 }?.let { xs[it] = wx; ys[it] = wy }
        xs[k] = x; ys[k] = y
        if (paired && anchorSpan == 0f) anchor()
        val dx = focusX() - anchorX
        val dy = focusY() - anchorY
        val travel = hypot(dx, dy)
        val spread = abs(span() - anchorSpan)
        val axis = if (abs(dy) >= abs(dx)) UP_DOWN else SIDEWAYS
        // One finger of a still pair moving alone along a scroller's axis can begin either gesture: the next sample says.
        val unsure = !lifted && with < 0 && still && scrolls and axis != 0 && at(0) != at(1)
        if (travel <= slop && spread <= slop || unsure) {
            if (!lifted) return WAITING
            if (!paired) return ENDED
            if (k == 0) { ids[0] = ids[1]; xs[0] = xs[1]; ys[0] = ys[1] }
            ids[1] = -1
            anchor()
            return WAITING
        }
        val together = !paired || if (axis == SIDEWAYS) (xs[0] - startX[0]) * (xs[1] - startX[1]) > 0f
            else (ys[0] - startY[0]) * (ys[1] - startY[1]) > 0f
        return if (travel > slop && (spread <= slop || together && 2f * travel >= spread) && scrolls and axis != 0) axis
            else TRANSFORM
    }

    private fun at(k: Int) = xs[k] == startX[k] && ys[k] == startY[k]
    private fun focusX() = if (paired) (xs[0] + xs[1]) * 0.5f else xs[0]
    private fun focusY() = if (paired) (ys[0] + ys[1]) * 0.5f else ys[0]
    private fun span() = if (paired) hypot(xs[0] - xs[1], ys[0] - ys[1]) else 0f
    private fun anchor() { anchorX = focusX(); anchorY = focusY(); anchorSpan = span() }

    companion object {
        /** Whether the pointer that came down in [e] is a finger in [region], which exact2 pairs with one down. exact2
         * hit-tests the finger instead, so a pressable node or an overlay inside the box is where the two differ. */
        fun joins(e: MotionEvent, region: RectF): Boolean {
            val i = e.actionIndex
            return e.getToolType(i) == MotionEvent.TOOL_TYPE_FINGER && region.contains(e.getX(i), e.getY(i))
        }

        const val WAITING = 0
        const val SIDEWAYS = 1
        const val UP_DOWN = 2
        const val TRANSFORM = 4
        const val ENDED = 8
    }
}
