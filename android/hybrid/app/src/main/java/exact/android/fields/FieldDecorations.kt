package exact.android

import android.graphics.Typeface
import android.text.NoCopySpan
import android.text.Spannable
import android.text.Spanned
import android.text.TextPaint
import android.text.TextUtils
import android.text.style.CharacterStyle
import android.text.style.MetricAffectingSpan
import android.text.style.UpdateAppearance
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.Base64

internal const val FIELD_DECORATIONS = true

private const val TAIL_MAGIC = 0x4F434544

// The scene's `FieldSpan`: seven words, and the bits of its flags.
private const val SPAN_BYTES = 28
private const val COLOUR = 1
private const val BACKGROUND = 2
private const val UNDERLINE = 8
private const val LINE_THROUGH = 16

/** The paint of a range of a field's text (LLP 1114.007). Later ranges are painted over earlier ones. */
internal data class DecorationRange(val start: Int, val end: Int, val flags: Int, val colour: Int, val background: Int)

open class DecoratedNode : LineInkNode() {
    internal var decorations: List<DecorationRange>? = null
}

internal fun SceneState.readDecorations(buf: ByteBuffer) {
    if (buf.remaining() < 4 || buf.getInt(buf.position()) != TAIL_MAGIC) return
    buf.int
    repeat(buf.int) { nodes[buf.int]?.removeDecorations() }
    repeat(buf.int) {
        val node = nodes[buf.int]
        val dark = buf.get().toInt() != 0
        val wire = readUtf8(buf)
        node?.decorations = decorationRanges(wire, dark)
    }
}

internal fun SceneNode.removeDecorations() {
    decorations = null
}

internal fun decorationRanges(wire: String, dark: Boolean): List<DecorationRange> {
    val words = ByteBuffer.wrap(Base64.getDecoder().decode(wire)).order(ByteOrder.LITTLE_ENDIAN)
    return List(words.remaining() / SPAN_BYTES) {
        val (start, end, flags) = List(3) { words.int }
        // Each colour is a light and a dark 0xRRGGBBAA.
        val (light, night, back, backNight) = List(4) { Integer.rotateRight(words.int, 8) }
        DecorationRange(start, end, flags, if (dark) night else light, if (dark) backNight else back)
    }
}

/**
 * The ranges to paint while [selected] shows the platform's highlight. A line draws its backgrounds over
 * that highlight, so they leave the selected text out.
 */
internal fun List<DecorationRange>.around(selected: IntRange?): List<DecorationRange> {
    if (selected == null) return this
    return flatMap { range ->
        if (range.flags and BACKGROUND == 0 || range.end <= selected.first || range.start > selected.last) {
            listOf(range)
        } else {
            listOf(
                range.copy(end = selected.first),
                range.copy(start = maxOf(range.start, selected.first), end = minOf(range.end, selected.last + 1), flags = range.flags and BACKGROUND.inv()),
                range.copy(start = selected.last + 1),
            ).filter { it.start < it.end }
        }
    }
}

/**
 * Paints a part of [whole] without measuring. It is not a `ParcelableSpan`, so the clipboard and the keyboard
 * receive the text alone.
 */
internal class DecorationSpan(val whole: DecorationRange, val flags: Int) : CharacterStyle(), UpdateAppearance, NoCopySpan {
    override fun updateDrawState(paint: TextPaint) {
        if (flags and COLOUR != 0) paint.color = whole.colour
        if (flags and BACKGROUND != 0) paint.bgColor = whole.background
        if (flags and UNDERLINE != 0) paint.isUnderlineText = true
        if (flags and LINE_THROUGH != 0) paint.isStrikeThruText = true
    }
}

/** Selection splits the paint spans. Keep the measuring spans independent of those splits. */
private class FieldFont(val face: Typeface) : MetricAffectingSpan(), NoCopySpan {
    override fun updateDrawState(paint: TextPaint) = updateMeasureState(paint)
    override fun updateMeasureState(paint: TextPaint) {
        paint.typeface = face
    }
}

private data class FontRun(val start: Int, val end: Int, val face: Typeface)

private fun Spannable.syncFonts(
    ranges: List<DecorationRange>, node: SceneNode, fonts: ExactFontRegistry?, base: Typeface,
) {
    val existing = getSpans(0, length, FieldFont::class.java)
    if (existing.isEmpty() && ranges.none { it.flags >= 256 }) return
    val changes = sortedMapOf<Int, MutableList<Int>>()
    ranges.forEachIndexed { index, range ->
        if (range.flags >= 256) {
            changes.getOrPut(range.start) { mutableListOf() }.add(index)
            changes.getOrPut(range.end) { mutableListOf() }.add(index)
        }
    }
    val styles = sortedSetOf<Int>()
    val weights = sortedSetOf<Int>()
    val wanted = mutableSetOf<FontRun>()
    var start = 0
    for ((end, indices) in changes) {
        // Later ranges win independently for each property.
        val style = if (styles.isEmpty()) 0 else ranges[styles.last()].flags and 768
        val weight = if (weights.isEmpty()) 0 else ranges[weights.last()].flags ushr 10
        if (style != 0 || weight != 0) {
            val requested = if (weight != 0) weight else node.fontWeight.takeIf { it > 0 } ?: 400
            val italic = if (style == 0) node.italic else style == 512
            val family = node.fontFamily
            val face = fonts?.resolveTypeface(family, requested, italic, opticalSize(family, node.fieldFontSize))
                ?: Typeface.create(base, requested, italic)
            wanted.add(FontRun(start, end, face))
        }
        for (index in indices) {
            val range = ranges[index]
            if (range.start == end) {
                if (range.flags and 768 != 0) styles.add(index)
                if (range.flags >= 1024) weights.add(index)
            } else {
                styles.remove(index)
                weights.remove(index)
            }
        }
        start = end
    }
    for (span in existing) {
        if (!wanted.remove(FontRun(getSpanStart(span), getSpanEnd(span), span.face))) removeSpan(span)
    }
    for (run in wanted) {
        setSpan(FieldFont(run.face), run.start, run.end, Spanned.SPAN_INCLUSIVE_EXCLUSIVE)
    }
}

/** The app's ranges where their characters are now. A selection can have split one into several spans. */
private fun Spanned.wholes(spans: Array<DecorationSpan>): List<DecorationRange> =
    spans.groupBy { it.whole }.map { (whole, parts) ->
        whole.copy(start = parts.minOf(::getSpanStart), end = parts.maxOf(::getSpanEnd))
    }

/**
 * Paint the ranges the app computed for the text in the editor. While the editor is ahead of the app, the ranges
 * stay on their characters, as a DOM `Range` does.
 */
internal fun ExactFieldHost.syncDecorations(binding: ExactFieldHost.FieldBinding) {
    val text = binding.view.text ?: return
    val node = scene.nodes[binding.id]?.takeIf { it.generation == binding.generation } ?: return
    val spans = text.getSpans(0, text.length, DecorationSpan::class.java)
    val ranges = node.decorations
    val from = binding.view.selectionStart
    val to = binding.view.selectionEnd
    val selected = (minOf(from, to) until maxOf(from, to)).takeIf { !it.isEmpty() && binding.view.isFocused }
    val held = text.wholes(spans)
    val current = if (ranges != null && !TextUtils.equals(text, node.text)) held else ranges.orEmpty()
    val wholes = current.filter {
        it.start >= 0 && it.start < it.end && it.end <= text.length
    }
    text.syncFonts(wholes, node, fonts, binding.view.typeface ?: Typeface.DEFAULT)
    if (wholes.isEmpty() && spans.isEmpty()) return
    val wanted = wholes.flatMap { whole -> listOf(whole).around(selected).map { whole to it } }
    val painted = held == wholes && spans.size == wanted.size && spans.indices.all {
        val (span, part) = spans[it] to wanted[it].second
        span.flags == part.flags && text.getSpanStart(span) == part.start && text.getSpanEnd(span) == part.end
    }
    if (painted) return
    spans.forEach(text::removeSpan)
    for ((whole, part) in wanted) {
        text.setSpan(DecorationSpan(whole, part.flags), part.start, part.end, Spanned.SPAN_INCLUSIVE_EXCLUSIVE)
    }
}
