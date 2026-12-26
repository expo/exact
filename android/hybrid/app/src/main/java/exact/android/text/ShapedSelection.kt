package exact.android

import android.graphics.Path
import android.graphics.RectF
import java.text.Bidi

/** The lines that Exact shaped for this text, or null while the platform's own lines stand on the screen. */
internal fun SceneState.shapedLines(node: SceneNode, density: Float): ShownLines? =
    tier2.shownDocument(node.id)?.let { ShapedLines(it, selectableText(node), density) }

/** The glyphs count in dp and in UTF-8 bytes, a selection in pixels and in UTF-16 units. */
private class ShapedLines(
    private val doc: ExglWire.DecodedDocument, private val text: String, private val density: Float,
) : ShownLines {
    private val directions by lazy {
        Bidi(text, if (doc.isRtl) Bidi.DIRECTION_RIGHT_TO_LEFT else Bidi.DIRECTION_LEFT_TO_RIGHT)
    }

    private fun rtl(at: Int) = directions.getLevelAt(at) and 1 != 0

    /** Go through the characters while [on] holds for the unit and the byte where one begins. */
    private inline fun walk(on: (Int, Int) -> Boolean): Pair<Int, Int> {
        var unit = 0
        var byte = 0
        while (unit < text.length && on(unit, byte)) {
            val character = text.codePointAt(unit)
            unit += Character.charCount(character)
            byte += if (character < 0x80) 1 else if (character < 0x800) 2 else if (character < 0x10000) 3 else 4
        }
        return unit to byte
    }

    private fun byteAt(at: Int) = walk { unit, _ -> unit < at }.second

    private fun unitAt(at: Int) = walk { _, byte -> byte < at }.first

    override fun gap(x: Float, y: Float): Int {
        val hit = GlyphTextRenderer.hitTestGlyph(doc, x / density, y / density) ?: return 0
        val start = unitAt(hit.start)
        val behind = start < text.length && x / density >= hit.middle != rtl(start)
        return if (behind) unitAt(hit.end) else start
    }

    override fun character(x: Float, y: Float): Int {
        val hit = GlyphTextRenderer.hitTestGlyph(doc, x / density, y / density) ?: return -1
        return if (hit.onLine && hit.start < hit.end) unitAt(hit.start) else -1
    }

    override fun caret(gap: Int, leading: Boolean, out: RectF): Boolean {
        val at = if (leading) gap else gap - 1
        val byte = byteAt(at)
        val rtl = rtl(at)
        // A line break has no glyph. Its caret stands behind the glyph before it.
        val end = GlyphTextRenderer.boxAround(doc, byte, out)
        val x = if ((leading && byte < end) != rtl) out.left else out.right
        out.set(x * density, out.top * density, x * density, out.bottom * density)
        return rtl
    }

    override fun highlight(start: Int, end: Int, out: Path) {
        out.reset()
        for (box in GlyphTextRenderer.selectionRects(doc, byteAt(start), byteAt(end))) {
            out.addRect(box.left * density, box.top * density, box.right * density, box.bottom * density, Path.Direction.CW)
        }
    }
}
