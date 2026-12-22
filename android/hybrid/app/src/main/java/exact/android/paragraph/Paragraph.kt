package exact.android

import android.graphics.Canvas
import android.graphics.Matrix
import android.graphics.Path
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.Region
import android.graphics.RegionIterator
import android.text.SpannableString
import android.text.SpannableStringBuilder
import android.text.Spanned
import android.text.StaticLayout
import android.text.TextPaint
import android.text.style.MetricAffectingSpan
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.ceil
import kotlin.math.roundToInt

internal const val INLINE_PARAGRAPHS = true

internal class PlanTextMeasurer(density: Float, fonts: ExactFontRegistry?, shaper: Any?) :
    TextMeasurer(density, fonts, shaper) {
    fun measureRuns(
        text: String,
        fontSize: Float,
        fontWeight: Int,
        fontFamily: Int,
        italic: Boolean,
        lineHeight: Float,
        spacingDp: Float,
        tabularNums: Boolean,
        maxWidth: Float,
        maxLines: Int,
        out: FloatArray,
        runs: ByteArray?,
    ) {
        if (runs == null || text.isEmpty()) {
            measure(text, fontSize, fontWeight, fontFamily, italic, lineHeight, spacingDp, tabularNums, maxWidth, maxLines, out)
            return
        }
        val paint = paintFor(fontSize, fontWeight, fontFamily, italic, tabularNums, spacingDp)
        val width = if (maxWidth.isFinite()) ceil(maxWidth * density).toInt() else Int.MAX_VALUE
        measureLines(styledText(text, runs), paint, width, lineHeight, maxLines, out)
    }

    private fun styledText(text: String, runs: ByteArray): SpannableString {
        val result = SpannableString(text)
        val buf = ByteBuffer.wrap(runs).order(ByteOrder.LITTLE_ENDIAN)
        var start = 0
        while (buf.hasRemaining()) {
            val end = buf.int
            val size = buf.float
            val weight = buf.short.toInt() and 0xFFFF
            val family = buf.short.toInt() and 0xFFFF
            val italic = buf.get().toInt() != 0
            val tabular = buf.get().toInt() != 0
            val paint = paintFor(size, weight, family, italic, tabular, buf.float)
            if (end > start) result.setSpan(InlineStyle(paint), start, end, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
            start = end
        }
        return result
    }
}

internal class InlineStyle(private val style: TextPaint, private val decoration: Int = 0) : MetricAffectingSpan() {
    override fun updateMeasureState(paint: TextPaint) {
        paint.textSize = style.textSize
        paint.letterSpacing = style.letterSpacing
        paint.typeface = style.typeface
        paint.fontFeatureSettings = style.fontFeatureSettings
    }

    override fun updateDrawState(paint: TextPaint) {
        updateMeasureState(paint)
        paint.color = style.color
        paint.isUnderlineText = (decoration and 1) != 0
        paint.isStrikeThruText = (decoration and 2) != 0
    }
}

internal fun SceneState.textRuns(node: SceneNode, accessible: Boolean, visit: (SceneNode) -> Unit) =
    walkRuns(node, accessible, null) { run, _ -> visit(run) }

private fun SceneState.walkRuns(
    node: SceneNode, accessible: Boolean, owner: SceneNode?, visit: (SceneNode, SceneNode?) -> Unit,
) {
    if (node.kind != KIND_TEXT || node.isCovered || (accessible && (node.isAxHidden || node.inert))) return
    val action = if (node.isPressable) node else owner
    if (node.children.isEmpty()) {
        if (node.text.isNotEmpty()) visit(node, action)
        return
    }
    for (id in node.children) nodes[id]?.let { walkRuns(it, accessible, action, visit) }
}

internal fun SceneState.paragraphText(node: SceneNode): String =
    if (node.children.isEmpty()) node.text
    else buildString { textRuns(node, accessible = true) { append(it.text) } }

internal fun SceneNode.paragraphInk(inherited: Int): Int = if (hasTextColor) textColor else inherited

internal fun CanvasPrimitives.drawParagraph(canvas: Canvas, scene: SceneState, node: SceneNode, width: Float, ink: Int) {
    paragraphLayout(scene, node, width, ink).draw(canvas)
}

private fun CanvasPrimitives.paragraphLayout(scene: SceneState, node: SceneNode, width: Float, ink: Int): StaticLayout {
    val color = node.paragraphInk(ink)
    return obtainLayout(node, width, color) {
        val text = SpannableStringBuilder()
        scene.textRuns(node, accessible = false) { run ->
            val paint = measurer.drawPaintFor(run, run.paragraphInk(color))
            text.append(node.layoutText(run.text), InlineStyle(paint, (run.textFlags shr 2) and 3), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
        }
        text
    }
}

// A selection across a break fills the rest of the line. Clip each line to its
// advance and preserve disjoint rectangles at changes in writing direction.
private fun StaticLayout.fragments(start: Int, end: Int, visit: (RectF) -> Unit) {
    val path = Path()
    val region = Region()
    val box = Rect()
    val scale = paint.density
    for (line in getLineForOffset(start)..getLineForOffset(end - 1)) {
        val from = maxOf(start, getLineStart(line))
        val visible = if (getEllipsisCount(line) > 0) {
            getLineStart(line) + getEllipsisStart(line)
        } else getLineVisibleEnd(line)
        val to = minOf(end, visible)
        if (from >= to) continue
        getSelectionPath(from, to, path)
        val clip = Region(
            getLineLeft(line).roundToInt(), getLineTop(line),
            getLineRight(line).roundToInt(), getLineBottom(line),
        )
        if (!region.setPath(path, clip)) continue
        val parts = RegionIterator(region)
        while (parts.next(box)) {
            visit(RectF(box.left / scale, box.top / scale, box.right / scale, box.bottom / scale))
        }
    }
}

private fun SceneState.inlineFragments(node: SceneNode, view: ExactCanvasView?, visit: (SceneNode, RectF) -> Unit) {
    // Accessibility may ask before the first draw. Populate the same layout the canvas will use.
    val glyphs = if (node.cachedLayout == null) tier2.inlineSelection(node.id) else null
    val layout = node.cachedLayout ?: if (glyphs == null && view != null) {
        view.primitives.paragraphLayout(this, node, node.labelWidth * view.primitives.density, view.ink())
    } else null
    if (layout == null && glyphs == null) return
    val edges = node.fieldHints
    var offset = 0
    walkRuns(node, false, null) { run, action ->
        val start = offset
        offset += if (glyphs == null) run.text.length else run.text.encodeToByteArray().size
        if (action == null || action === node || action.inert || action.opacity <= 0f) return@walkRuns
        if (glyphs != null) {
            for (rect in glyphs(start, offset)) visit(action, rect)
        } else if (layout != null) {
            layout.fragments(start, offset) { rect ->
                if (edges != null) rect.offset(edges.left, edges.top)
                visit(action, rect)
            }
        }
    }
}

internal fun SceneState.inlineHit(node: SceneNode, x: Float, y: Float, accessible: Boolean): Pair<SceneNode, RectF>? {
    var hit: Pair<SceneNode, RectF>? = null
    inlineFragments(node, null) { action, rect ->
        if (rect.contains(x, y) && !action.isPointerNone &&
            (if (accessible) !isEffectivelyAxHidden(action.id) else !action.isDisabled)
        ) hit = action to rect
    }
    return hit
}

internal fun ExactCanvasView.inlineBounds(scene: SceneState, node: SceneNode, matrix: Matrix, clip: Rect): Map<Int, Rect> {
    val bounds = linkedMapOf<Int, Rect>()
    val density = primitives.density
    scene.inlineFragments(node, this) { action, rect ->
        if (scene.isEffectivelyAxHidden(action.id)) return@inlineFragments
        matrix.mapRect(rect)
        val pixels = Rect(
            (rect.left * density).roundToInt(), (rect.top * density).roundToInt(),
            (rect.right * density).roundToInt(), (rect.bottom * density).roundToInt(),
        )
        if (!pixels.intersect(clip)) return@inlineFragments
        if (scene.coveredByLaterSibling(
                node.id, pixels.left / density, pixels.top / density, pixels.right / density, pixels.bottom / density,
                ::gestureTransform, height / density, renderRootOverride, forAccessibility = true,
                hiddenReorderRowId = hiddenReorderRowId(),
            )
        ) return@inlineFragments
        bounds.getOrPut(action.id) { Rect() }.union(pixels)
    }
    return bounds
}
