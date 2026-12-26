package exact.android

import android.widget.OverScroller
import kotlin.math.roundToInt

internal const val SCROLL_DRAGS = true

private const val SCROLL_DRAG_START = 40
private const val SCROLL_DRAG_END = 64

internal fun scrollDrags(view: ExactCanvasView, scene: SceneState) = ScrollDrags(view, scene)

/** Tells a scroller's listeners that a finger began to drag it, and once that the drag ended. */
internal class ScrollDrags(private val view: ExactCanvasView, private val scene: SceneState) {
    private var id = 0
    private var generation = 0

    fun began(node: SceneNode) {
        if (node.flags and FLAG_SCROLL_DRAGS == 0) return
        id = node.id
        generation = node.generation
        view.commitGesture(id, SCROLL_DRAG_START, "")
    }

    /**
     * The finger lifted at [velocity] pixels a second, positive as the offset grows, and [fling] moves
     * the scroller on. A cancelled drag has neither.
     */
    fun ended(across: Boolean = false, velocity: Float = 0f, fling: OverScroller? = null) {
        val node = scene.nodes[id]?.takeIf { it.generation == generation }
        id = 0
        if (node == null) return
        val density = view.primitives.density
        // Core can have moved the rows under this finger. The canvas's own offset follows later.
        val shift = if (LIST_PLACEMENT) scene.placements.shownScrollY(scene, node) - node.scrollY else 0f
        var left = node.scrollX
        var top = node.scrollY
        // A fling against an edge ends where it starts.
        val settling = fling != null &&
            if (across) fling.finalX != (left * density).roundToInt() else fling.finalY != (top * density).roundToInt()
        if (settling) if (across) left = fling!!.finalX / density else top = fling!!.finalY / density
        // Zero, not minus zero, when the finger rests.
        val speed = velocity / density / 1000f + 0f
        val release = if (across) "$speed,0" else "0,$speed"
        // Widened as a scroll report is, so that the offset at rest equals this one.
        val target = "${left.toDouble()},${(top + shift).toDouble()}"
        view.commitGesture(node.id, SCROLL_DRAG_END, "$release,$target,${if (settling) 1 else 0}")
    }
}
