package exact.android

import android.animation.ValueAnimator
import android.graphics.Canvas
import android.graphics.Color
import android.os.SystemClock
import android.view.View
import android.view.ViewConfiguration
import android.view.animation.PathInterpolator
import java.nio.ByteBuffer
import kotlin.math.max
import kotlin.math.roundToInt

internal const val EXACT_PRESS_FEEDBACK_ENABLED: Boolean = true

private const val PRESS_TAIL_MAGIC = 0x45585046
private const val HAS_OPACITY = 1
private const val OPACITY_ABSOLUTE = 2
private const val HAS_SCALE = 4
private const val HAS_BACKGROUND = 8
private const val DURATION_MS = 120L
private const val HELD = Long.MAX_VALUE

/**
 * The look a button takes under the finger from its `:active` styles: scale, opacity and background.
 * It replaces the Material ripple on that button. The timing is the iOS host's: 120 ms ease-out each
 * way. A tap shorter than that still reaches the pressed look before it returns.
 *
 * Video and native views inside the button are separate Android views and keep their size.
 */
internal class ExactPressFeedback {
    private class Row(val flags: Int, val opacity: Float, val scale: Float, val background: Int)

    private class Pose(val view: View, val from: Float, val startMs: Long, val durationMs: Long) {
        var releaseMs = HELD
        var progress = from
    }

    private var rows = HashMap<Int, Row>(8)
    private val poses = HashMap<Int, Pose>(2)
    private val ease by lazy(LazyThreadSafetyMode.NONE) { PathInterpolator(0f, 0f, 0.58f, 1f) }
    private var heldId = 0
    private var waiting: View? = null
    private val begin = Runnable { start() }

    fun clear() {
        cancel()
        rows.clear()
        poses.clear()
    }

    /** Replace the rows with the list a delta carries. A whole delta without the tail has none. */
    fun applyTail(buf: ByteBuffer, whole: Boolean) {
        if (buf.remaining() < 4 || buf.getInt(buf.position()) != PRESS_TAIL_MAGIC) {
            if (whole) clear()
            return
        }
        buf.int
        check(buf.remaining() >= 4) { "truncated EXPF press tail" }
        val count = buf.int
        check(count >= 0 && count <= buf.remaining() / 20) {
            "truncated EXPF rows: count=$count remaining=${buf.remaining()}"
        }
        val next = HashMap<Int, Row>(count * 2)
        repeat(count) { next[buf.int] = Row(buf.int, buf.float, buf.float, buf.int) }
        rows = next
        poses.keys.retainAll(next.keys)
    }

    /**
     * The finger went down on [id]. False when the button has no look of its own. [inScroller] waits
     * the platform's tap timeout, so a touch that becomes a scroll shows nothing.
     */
    fun press(view: View, id: Int, inScroller: Boolean): Boolean {
        cancel()
        if (!rows.containsKey(id)) return false
        heldId = id
        waiting = view
        if (inScroller) view.postDelayed(begin, ViewConfiguration.getTapTimeout().toLong()) else start()
        return true
    }

    /** The finger lifted on the button. */
    fun release() {
        if (waiting != null) start()
        letGo()
    }

    /** The touch became a scroll or a gesture. */
    fun cancel() {
        waiting?.removeCallbacks(begin)
        waiting = null
        letGo()
    }

    private fun start() {
        val view = waiting ?: return
        view.removeCallbacks(begin)
        waiting = null
        val duration = if (ValueAnimator.areAnimatorsEnabled()) DURATION_MS else 0L
        val from = poses[heldId]?.progress ?: 0f
        poses[heldId] = Pose(view, from, SystemClock.uptimeMillis(), duration)
        // Join the current frame, as the ripple does.
        view.invalidate()
    }

    private fun letGo() {
        val pose = poses[heldId]
        heldId = 0
        if (pose == null || pose.releaseMs != HELD) return
        pose.releaseMs = max(SystemClock.uptimeMillis(), pose.startMs + pose.durationMs)
        pose.view.postInvalidateOnAnimation()
    }

    /** A moving button and its ancestors draw directly: a cached picture would keep one frame. */
    fun blocksCache(scene: SceneState, id: Int): Boolean {
        for (pressed in poses.keys) {
            var node = scene.nodes[pressed]
            while (node != null) {
                if (node.id == id) return true
                node = scene.nodes[node.parentId]
            }
        }
        return false
    }

    /** Take this frame's step for [id] and scale [canvas], whose origin is the button's, about its centre. */
    fun transform(canvas: Canvas, id: Int, wPx: Float, hPx: Float) {
        val pose = poses[id] ?: return
        val row = rows[id] ?: return
        val now = SystemClock.uptimeMillis()
        val released = now >= pose.releaseMs
        val passed = now - if (released) pose.releaseMs else pose.startMs
        val done = passed >= pose.durationMs
        val eased = if (done) 1f else ease.getInterpolation(passed.toFloat() / pose.durationMs)
        pose.progress = if (released) 1f - eased else pose.from + (1f - pose.from) * eased
        if (released && done) {
            poses.remove(id)
            return
        }
        if (!done || pose.releaseMs != HELD) pose.view.postInvalidateOnAnimation()
        if (row.flags and HAS_SCALE != 0) {
            val scale = 1f + (row.scale - 1f) * pose.progress
            canvas.scale(scale, scale, wPx * 0.5f, hPx * 0.5f)
        }
    }

    fun opacity(node: SceneNode): Float {
        val pose = poses[node.id] ?: return node.opacity
        val row = rows[node.id]?.takeIf { it.flags and HAS_OPACITY != 0 } ?: return node.opacity
        val target = if (row.flags and OPACITY_ABSOLUTE != 0) row.opacity else row.opacity * node.opacity
        return node.opacity + (target - node.opacity) * pose.progress
    }

    fun background(node: SceneNode): Int {
        val pose = poses[node.id] ?: return node.bgColor
        val row = rows[node.id]?.takeIf { it.flags and HAS_BACKGROUND != 0 } ?: return node.bgColor
        return mix(node.bgColor, row.background, pose.progress)
    }

    /** Weigh the channels by alpha, so a fill that fades in from nothing keeps its own hue. */
    private fun mix(from: Int, to: Int, t: Float): Int {
        val a = Color.alpha(from) * (1f - t)
        val b = Color.alpha(to) * t
        val alpha = a + b
        if (alpha <= 0f) return 0
        fun channel(x: Int, y: Int) = ((x * a + y * b) / alpha).roundToInt()
        return Color.argb(
            alpha.roundToInt(),
            channel(Color.red(from), Color.red(to)),
            channel(Color.green(from), Color.green(to)),
            channel(Color.blue(from), Color.blue(to)),
        )
    }
}
