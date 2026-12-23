package exact.android

import android.os.Build
import android.view.View
import android.view.WindowInsets
import android.view.WindowInsetsAnimation
import kotlin.math.abs

open class KeyboardOwner : PlacementOwner() {
    internal val keyboardMotion = KeyboardMotion(this as SceneState)
}

/**
 * Follows the software keyboard frame by frame (LLP 1172.012 E10).
 *
 * The session lays out once, for the inset at the end of the animation. Each frame draws the boxes
 * that layout moved between their places in the two layouts, by the inset on screen. A scroll offset
 * stays the final layout's, which gestures and reports use. Only where it is shown moves.
 */
internal class KeyboardMotion(private val scene: SceneState) {
    private class Box(val y: Float, val height: Float, val clipY: Float, val clipHeight: Float) {
        constructor(node: SceneNode) : this(node.y, node.height, node.clipY, node.clipH)

        operator fun minus(o: Box) = Box(y - o.y, height - o.height, clipY - o.clipY, clipHeight - o.clipHeight)
        val isZero get() = y == 0f && height == 0f && clipY == 0f && clipHeight == 0f
    }

    /** A node in the layout the keyboard leaves, and the scroll offset it showed. */
    private class Left(node: SceneNode, val scrollY: Float) {
        val generation = node.generation
        val box = Box(node)
        val contentHeight = node.contentHeight
    }

    private class Shift(left: Left, node: SceneNode, var start: Float) {
        val generation = node.generation
        val leftContent = left.contentHeight
        var to = Box(node)
        var contentHeight = node.contentHeight
        val by = left.box - to
        val offset = node.scrollY
        val scrollBy = left.scrollY - offset
        var scroll = 0f
        var range = 0f

        fun committed(node: SceneNode) {
            to = Box(node)
            contentHeight = node.contentHeight
        }

        // Content that fits is reported as tall as its viewport, so only the smaller viewport bounds it.
        fun scrollable(height: Float): Float {
            val content = if (contentHeight > to.height) contentHeight else minOf(contentHeight, leftContent)
            return (content - height).coerceAtLeast(0f)
        }
    }

    private val shifts = HashMap<Int, Shift>()
    private var leaving: Map<Int, Left>? = null
    private var laidOut: WindowSample? = null
    private var animation: Any? = null
    private var onFrame: () -> Unit = {}
    private var onStill: (() -> Unit)? = null
    private var keyboard = 0f
    private var from = 0f

    // What remains of the travel above the system bar, and of the keyboard's own.
    private var above = 0f
    private var whole = 0f
    private var heldAbove = 0f
    private var heldWhole = 0f

    fun attach(root: View, onFrame: () -> Unit) {
        if (Build.VERSION.SDK_INT < 30) return
        this.onFrame = onFrame
        val density = root.resources.displayMetrics.density
        root.setWindowInsetsAnimationCallback(
            object : WindowInsetsAnimation.Callback(DISPATCH_MODE_CONTINUE_ON_SUBTREE) {
                override fun onPrepare(animation: WindowInsetsAnimation) {
                    if (animation.typeMask and WindowInsets.Type.ime() != 0) begin(animation)
                }

                override fun onProgress(insets: WindowInsets, running: MutableList<WindowInsetsAnimation>): WindowInsets {
                    move(insets.getInsets(WindowInsets.Type.ime()).bottom / density)
                    return insets
                }

                override fun onEnd(animation: WindowInsetsAnimation) {
                    // Reversing the keyboard ends one animation and prepares the next in the same call.
                    if (end(animation)) root.post(::settle)
                }
            },
        )
    }

    /** End the canvas at the keyboard once it is still. Until then the canvas continues behind it. */
    fun pad(window: WindowSample, bottom: Float, pad: (WindowSample) -> Unit) {
        val still = { pad(window.copy(bottom = bottom)) }
        if (animation == null || bottom <= window.bottom) {
            onStill = null
            still()
        } else {
            pad(window)
            onStill = still
        }
    }

    /** Put every box at its committed place while a delta laid out for [window] is applied. */
    fun hold(window: WindowSample) {
        val previous = laidOut
        val shown = HashMap<Int, Float>()
        if (whole != 0f && previous != window) {
            for (id in shifts.keys) scene.nodes[id]?.let { shown[id] = shownScrollY(it, it.scrollY) }
        }
        laidOut = window
        heldAbove = above
        heldWhole = whole
        present(0f, 0f)
        if (previous == null || previous == window) return
        if (animation != null && previous == window.copy(keyboard = previous.keyboard)) {
            from = previous.keyboard
            leaving = scene.nodes.mapValues { (id, node) -> Left(node, shown[id] ?: node.scrollY) }
        } else {
            // Distances measured in another window, such as before a rotation, do not apply.
            shifts.clear()
        }
    }

    /** Return the boxes to where the keyboard is. */
    fun release() {
        val left = leaving
        leaving = null
        if (animation == null) keyboard = laidOut!!.keyboard
        if (left == null) {
            shifts.entries.removeAll { (id, shift) ->
                val node = scene.nodes[id]
                node?.generation != shift.generation || node.animatingLayout
            }
            for ((id, shift) in shifts) shift.committed(scene.nodes.getValue(id))
        } else {
            shifts.clear()
            for ((id, was) in left) {
                val node = scene.nodes[id] ?: continue
                // An authored layout transition owns its box, and a sheet places its own card.
                if (node.generation != was.generation || node.animatingLayout) continue
                val shift = Shift(was, node, if (heldWhole == 0f) 1f else 0f)
                if (!(shift.by.isZero && shift.scrollBy == 0f) && !inDialog(node)) shifts[id] = shift
            }
        }
        if (shifts.isEmpty()) return
        if (left == null) present(heldAbove, heldWhole) else follow()
        onFrame()
    }

    /** Run [block] on committed geometry between frames. */
    fun <T> settled(block: () -> T): T {
        val a = above
        val w = whole
        if (w == 0f) return block()
        present(0f, 0f)
        try {
            return block()
        } finally {
            present(a, w)
        }
    }

    /** Where a scroller at [y] in the final layout is shown now. */
    fun shownScrollY(node: SceneNode, y: Float): Float {
        val shift = (if (whole == 0f) null else shifts[node.id]) ?: return y
        return (y + shift.scroll).coerceIn(0f, shift.range)
    }

    /** The height to decode a displaced image at. */
    fun imageHeight(node: SceneNode): Float? = if (whole == 0f) null else shifts[node.id]?.to?.height

    fun begin(animation: Any) {
        this.animation = animation
    }

    fun move(keyboard: Float) {
        if (animation == null) return
        this.keyboard = keyboard
        if (shifts.isEmpty()) return
        follow()
        onFrame()
    }

    fun end(animation: Any): Boolean {
        if (this.animation !== animation) return false
        this.animation = null
        return true
    }

    fun settle() {
        if (animation != null) return
        keyboard = laidOut?.keyboard ?: 0f
        onStill?.invoke()
        onStill = null
        if (shifts.isEmpty()) return
        present(0f, 0f)
        shifts.clear()
        onFrame()
    }

    // The keyboard covers the system bar, so it displaces what sits above the bar only once it is taller.
    private fun inset(keyboard: Float) = maxOf(laidOut?.bottom ?: 0f, keyboard)

    private fun follow() {
        val to = laidOut!!.keyboard
        present(remaining(inset(from), inset(to), inset(keyboard)), remaining(from, to, keyboard))
    }

    private fun remaining(from: Float, to: Float, at: Float) =
        if (from == to) 0f else ((to - at) / (to - from)).coerceIn(0f, 1f)

    private fun present(nextAbove: Float, nextWhole: Float) {
        if (nextAbove == above && nextWhole == whole) return
        above = nextAbove
        whole = nextWhole
        val travel = abs((laidOut?.keyboard ?: 0f) - from)
        // A box that rested behind the system bar travels the bar's height as well.
        fun remains(by: Float) = if (abs(abs(by) - travel) < 0.5f) whole else above
        fun at(by: Float) = by * remains(by)
        for ((id, shift) in shifts) {
            val node = scene.nodes[id] ?: continue
            val to = shift.to
            val by = shift.by
            node.y = to.y + at(by.y)
            node.height = to.height + at(by.height)
            node.clipY = to.clipY + at(by.clipY)
            node.clipH = to.clipHeight + at(by.clipHeight)
            // The largest scroll offset stays the final layout's.
            node.contentHeight = shift.contentHeight + at(by.height)
            shift.range = shift.scrollable(node.height)
            // A keyboard that turns back starts at the offset shown then, and Android may first return it
            // to the bottom.
            val scrolls = remains(shift.scrollBy)
            shift.start = maxOf(shift.start, scrolls)
            val scrollBy = if (scrolls == 0f) 0f else shift.scrollBy * scrolls / shift.start
            shift.scroll = (shift.offset + scrollBy).coerceIn(0f, shift.range) - shift.offset
            val moved = by.height == 0f && by.clipY == 0f && by.clipHeight == 0f
            scene.markEnclosingRowDirty(if (moved) node.parentId else id)
        }
    }

    private fun inDialog(node: SceneNode): Boolean {
        var cur: SceneNode? = node
        for (depth in 0 until MAX_SCENE_DEPTH) {
            if (cur == null) return false
            if (cur.isDialogRoot) return true
            cur = scene.nodes[cur.parentId]
        }
        return false
    }
}
