package exact.android

import android.graphics.Canvas
import android.os.SystemClock
import exact.android.predictiveback.ExactPredictiveBack

internal class CanvasZoomTransition(private val density: Float, private val scheduleFrame: () -> Unit, private val cancelFrame: () -> Unit) {
    private val seenVisits = HashSet<Long>(8)
    private val bypassIds = HashSet<Int>(8)
    var nodeId = 0; private set
    private var startMs = 0L
    private var deltaX = 0f
    private var deltaY = 0f
    private var fromW = 0f
    private var fromH = 0f

    fun clear() {
        nodeId = 0
        bypassIds.clear()
        cancelFrame()
    }

    fun isBypassNode(id: Int): Boolean = nodeId != 0 && bypassIds.contains(id)

    fun isAncestorBypass(id: Int): Boolean = nodeId != 0 && id != nodeId && bypassIds.contains(id)

    private fun rebuildBypassIds(scene: SceneState, targetId: Int) {
        bypassIds.clear()
        var cur = targetId
        var steps = 0
        while (cur != 0 && steps < 64) {
            bypassIds.add(cur)
            cur = scene.nodes[cur]?.parentId ?: 0
            steps++
        }
    }

    fun sync(scene: SceneState, renderRootOverride: Int) {
        if (renderRootOverride != 0 || !android.animation.ValueAnimator.areAnimatorsEnabled()) {
            if (nodeId != 0) clear()
            return
        }
        var activeVisit = 0L
        var activeNode = 0
        var activeSource = 0
        for (i in 0 until scene.entries.size) {
            val e = scene.entries[i]
            if (e.selected && e.nodeId != 0 && e.sourceNode != 0 && e.isBackTop) {
                activeVisit = e.visit
                activeNode = e.nodeId
                activeSource = e.sourceNode
            }
        }
        if (activeVisit != 0L && !seenVisits.contains(activeVisit)) {
            val src = scene.nodes[activeSource]
            val dst = scene.nodes[activeNode]
            if (src != null && dst != null && src.width > 0f && src.height > 0f && dst.width > 0f && dst.height > 0f) {
                seenVisits.add(activeVisit)
                val srcOrigin = ExactPredictiveBack.absOriginPx(scene, activeSource, density)
                val dstOrigin = ExactPredictiveBack.absOriginPx(scene, activeNode, density)
                nodeId = activeNode
                rebuildBypassIds(scene, activeNode)
                deltaX = ExactPredictiveBack.unpackOriginX(srcOrigin) - ExactPredictiveBack.unpackOriginX(dstOrigin)
                deltaY = ExactPredictiveBack.unpackOriginY(srcOrigin) - ExactPredictiveBack.unpackOriginY(dstOrigin)
                fromW = src.width * density
                fromH = src.height * density
                startMs = SystemClock.uptimeMillis()
                cancelFrame()
                scheduleFrame()
            }
        }
        if (nodeId != 0) {
            if (scene.nodes[nodeId] == null || !scene.entries.any { it.selected && it.isBackTop && it.nodeId == nodeId }) {
                clear()
            } else {
                rebuildBypassIds(scene, nodeId)
            }
        }
        if (seenVisits.isNotEmpty()) {
            seenVisits.retainAll { v -> scene.entries.any { it.visit == v } }
        }
    }

    fun applyTransform(
        canvas: Canvas, id: Int, xPx: Float, yPx: Float, wPx: Float, hPx: Float,
        colClipWPx: Float, viewHeight: Float, gestureActive: Boolean,
    ): Boolean {
        if (nodeId == 0 || id != nodeId || wPx <= 0f || hPx <= 0f) return false
        val elapsed = (SystemClock.uptimeMillis() - startMs).coerceAtLeast(0L)
        val duration = 260f
        if (elapsed >= duration || gestureActive) {
            clear()
            return false
        }
        val raw = elapsed / duration
        val inv = 1f - raw
        val t = 1f - inv * inv * inv
        val sx = (fromW / wPx) + (1f - fromW / wPx) * t
        val sy = (fromH / hPx) + (1f - fromH / hPx) * t
        val dx = deltaX * (1f - t)
        val dy = deltaY * (1f - t)
        if (colClipWPx > 0f) {
            canvas.clipRect(xPx, yPx, xPx + colClipWPx, yPx + hPx.coerceAtLeast(viewHeight))
        }
        canvas.translate(xPx + dx, yPx + dy)
        canvas.scale(sx, sy)
        scheduleFrame()
        return true
    }
}
