package exact.android

import android.content.Context
import android.view.MotionEvent
import android.view.ViewConfiguration
import java.nio.ByteBuffer

internal const val INTEREST = true

open class InterestNode : DescribedNode() {
    internal var hintId = 0
}

internal val SceneNode.hasHint get() = hintId != 0

internal fun SceneNode.readInterest(buf: ByteBuffer) {
    hintId = if (buf.get(buf.position()).toInt() == 0x2d) {
        buf.get()
        buf.int
    } else 0
}

internal fun SceneNode.forgetInterest() {
    hintId = 0
}

// Read the mounted popover on demand. A change of its text need not revise the button.
internal fun SceneState.hint(node: SceneNode): String? {
    if (node.hintId == 0) return null
    val root = nodes[node.hintId] ?: return null
    if (root.children.isEmpty()) return root.text.takeIf { it.isNotBlank() }
    val words = mutableListOf<String>()
    fun visit(id: Int) {
        val part = nodes[id] ?: return
        if (part.text.isNotBlank()) words.add(part.text)
        part.children.forEach(::visit)
    }
    visit(node.hintId)
    return words.joinToString(" ").ifBlank { null }
}

abstract class InterestCanvas(context: Context) : SurfaceCanvas(context) {
    internal var pendingHint: Runnable? = null
}

private fun ExactCanvasView.invoker(hit: CanvasHitResult): SceneNode? {
    var node = scene.nodes[hit.topId] ?: scene.nodes[hit.pressableId]
    while (node != null) {
        if (node.hintId != 0) return node.takeUnless { it.isDisabled || it.inert }
        node = scene.nodes[node.parentId]
    }
    return null
}

internal fun ExactCanvasView.hoverHint(event: MotionEvent) {
    val next = if (event.actionMasked == MotionEvent.ACTION_HOVER_EXIT) null else {
        invoker(hitTest(event.x / density, event.y / density))?.let(scene::hint)
    }
    if (tooltipText == next) return
    if (tooltipText != null) tooltipText = null
    if (next != null) tooltipText = next
}

internal fun ExactCanvasView.holdHint(hit: CanvasHitResult, event: MotionEvent) {
    endHint()
    val node = invoker(hit) ?: return
    if (hit.contextId != 0 || TEXT_SELECTION && hit.selectsText(scene) ||
        hit.gestures.any { id -> scene.nodes[id]?.let { it.isReorderHandle || "long-press" in it.gestureSpec } == true }
    ) return
    val x = event.x
    val y = event.y
    val token = node.inputIdentity()
    val hold = Runnable {
        pendingHint = null
        if (!isShown || !isAnnouncementSurfaceActive() || node.inputToken !== token ||
            invoker(hitTest(x / density, y / density)) !== node) return@Runnable
        val text = scene.hint(node) ?: return@Runnable
        cancelActivePress()
        tooltipText = text
        performLongClick(x, y)
    }
    pendingHint = hold
    postDelayed(hold, ViewConfiguration.getLongPressTimeout().toLong())
}

internal fun ExactCanvasView.endHint() {
    pendingHint?.let { removeCallbacks(it) }
    pendingHint = null
    if (tooltipText != null) tooltipText = null
}
