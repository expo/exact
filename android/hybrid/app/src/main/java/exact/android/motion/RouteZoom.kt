package exact.android

import exact.android.ExactPredictiveBack.StackFrame
import exact.android.ExactPredictiveBack.StackTarget
import java.nio.ByteBuffer
import kotlin.math.max
import kotlin.math.min

internal const val ROUTE_ZOOM = true
internal const val ROUTE_ZOOM_MS = 300L
private const val ROUTE_SOURCES_TAIL_MAGIC = 0x5A535243

/** Read the node that each page grows out of, after the pages themselves. */
internal fun SceneState.readRouteSources(buf: ByteBuffer) {
    val start = buf.position()
    if (buf.remaining() < 8 || buf.int != ROUTE_SOURCES_TAIL_MAGIC) {
        buf.position(start)
        return
    }
    val count = buf.int
    check(count >= 0 && count <= buf.remaining() / 8) {
        "truncated ZSRC tail: count=$count remaining=${buf.remaining()}"
    }
    repeat(count) {
        val page = entryByNode[buf.int]
        val source = buf.int
        page?.sourceNode = source
    }
}

/**
 * Where a page that was just pushed grows from. The preview of Back draws it: the page starts
 * over its source and settles into place, like a page that a Back let go of.
 */
internal open class RouteZoom {
    /** The pages in view at the last change. A push leaves one of them beneath the new page. */
    private var shown = LongArray(0)
    var zooming = false
        private set
    private var x = 0f
    private var y = 0f
    private var width = 0f
    private var height = 0f
    private var radius = 0f

    /** Whether `page` was just pushed over the page that shows its source. */
    fun growsFrom(scene: SceneState, page: StackTarget?, density: Float, width: Float, height: Float): Boolean {
        val before = shown
        shown = scene.entries.filter { scene.nodes[it.nodeId]?.isCovered == false }.map { it.visit }.toLongArray()
        // A replacement or a switch of tabs reveals a page that was not in view.
        if (page == null || page.singleIncomingVisit !in before || page.outgoingVisit in before) return false
        val source = scene.nodes[scene.entryByNode[page.outgoingNodeId]?.sourceNode ?: 0] ?: return false
        // A field is a view of its own and would not be cut to the shape of the page.
        if (ExactPredictiveBack.anyHasEditableDescendant(scene, intArrayOf(page.outgoingNodeId))) return false
        val origin = ExactPredictiveBack.absOriginPx(scene, source.id, density)
        val left = ExactPredictiveBack.unpackOriginX(origin)
        val top = ExactPredictiveBack.unpackOriginY(origin)
        val clip = floatArrayOf(0f, 0f, width, height)
        ExactPredictiveBack.computeAncestorClipRect(scene, source.id, density, clip)
        val seenWidth = min(left + source.shownWidth * density, min(clip[2], width)) - max(left, max(clip[0], 0f))
        val seenHeight = min(top + source.shownHeight * density, min(clip[3], height)) - max(top, max(clip[1], 0f))
        if (seenWidth < 1f || seenHeight < 1f) return false
        val at = ExactPredictiveBack.absOriginPx(scene, page.outgoingNodeId, density)
        x = left - ExactPredictiveBack.unpackOriginX(at)
        y = top - ExactPredictiveBack.unpackOriginY(at)
        this.width = source.shownWidth * density
        this.height = source.shownHeight * density
        radius = source.radiusTL * density
        zooming = true
        return true
    }

    /** `remaining` falls from 1, where the page covers its source, to 0, where it is in place. */
    fun zoomFrame(remaining: Float, width: Float, height: Float): StackFrame? {
        if (!zooming) return null
        // The page keeps its proportions, and what the source's shape has no room for is cut off.
        val scale = 1f + (max(this.width / width, this.height / height) - 1f) * remaining
        return StackFrame(
            outgoingTxPx = x * remaining,
            outgoingTyPx = y * remaining,
            outgoingScale = scale,
            pivotXPx = 0f,
            pivotYPx = 0f,
            cornerRadiusPx = radius * remaining / scale,
            scrimAlpha = 0.16f * (1f - remaining),
            borderAlpha = 0f,
            incomingTxPx = 0f,
            incomingScale = 1f,
            outgoingWidthPx = (width + (this.width - width) * remaining) / scale,
            outgoingHeightPx = (height + (this.height - height) * remaining) / scale,
            outgoingAlpha = min(1f, 4f * (1f - remaining)),
        )
    }

    fun endZoom() {
        zooming = false
    }
}
