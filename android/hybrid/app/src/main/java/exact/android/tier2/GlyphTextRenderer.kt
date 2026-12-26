package exact.android

import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import android.graphics.fonts.Font
import android.graphics.fonts.FontStyle
import android.graphics.fonts.FontVariationAxis
import android.graphics.fonts.SystemFonts
import android.os.Build
import java.io.File
import java.util.TreeMap
import kotlin.math.max
import kotlin.math.min
import kotlin.math.round

/**
 * Android Tier-2 glyph renderer (`LLP 1186` Q6, `LLP 1186.003`, `LLP 1236.000` D2/D4).
 *
 * Paints decoded `EXGL` v1–v3 glyph documents (`ExglWire.DecodedDocument`) natively via
 * Android API 31+ `Canvas.drawGlyphs` with variable-font axis fidelity (`path#ttcIndex?axes`),
 * pre-validating every run's font before painting so any unresolvable font or invalid payload
 * falls back cleanly to `ExactCanvasView.drawTextFast`.
 */
class GlyphTextRenderer {
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val decoPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }
    private val fontCache = HashMap<String, Font?>()
    private val scaledPos = FloatArray(1024)
    private var fontRegistry: ExactFontRegistry? = null

    fun attachFonts(registry: ExactFontRegistry?) {
        fontRegistry = registry
        fontCache.clear()
    }

    fun clearCaches() {
        fontCache.clear()
    }

    /**
     * Whether [draw] paints `doc`. Every font is resolved before the first draw call, so that a
     * text never mixes glyph-drawn and fallback-drawn runs.
     */
    fun draws(doc: ExglWire.DecodedDocument, faceKeys: Map<Int, String>): Boolean =
        Build.VERSION.SDK_INT >= 31 && doc.lines.isNotEmpty() && doc.lines.all { line ->
            line.runs.all { it.glyphIds.isEmpty() || resolveApi31Font(faceKeys[it.faceIndex] ?: "sans-serif") != null }
        }

    /**
     * Paints `doc` onto `canvas`. Returns `false` if the document is empty, API < 31 cannot
     * draw native glyphs, or any run's font cannot be resolved (leaving the canvas clean so
     * the caller falls back to `drawTextFast`).
     */
    fun draw(
        canvas: Canvas,
        scene: SceneState,
        node: SceneNode,
        doc: ExglWire.DecodedDocument,
        faceKeys: Map<Int, String>,
        density: Float,
        isDarkMode: Boolean,
    ): Boolean {
        if (!draws(doc, faceKeys)) return false

        if (INLINE_PARAGRAPHS) scene.runBackgrounds(node)?.let { drawBackgrounds(canvas, doc, it, density) }

        val fallbackColor = if (isDarkMode) 0xFFF8FAFC.toInt() else 0xFF0F172A.toInt()
        val defaultArgb = if (node.hasTextColor) node.textColor else fallbackColor

        // The wire names only the light color of a run, and joins neighbours that differ in the dark one.
        val inks = if (INLINE_PARAGRAPHS) scene.runInks(node, defaultArgb) else null
        for (line in doc.lines) {
            for (run in line.runs) {
                val count = run.glyphIds.size
                if (count == 0) continue
                val fontSizePx = Float.fromBits(run.sizeBits) * density
                val font = resolveApi31Font(faceKeys[run.faceIndex] ?: "sans-serif") ?: return false
                paint.textSize = fontSizePx

                val pos = if (count * 2 <= scaledPos.size) scaledPos else FloatArray(count * 2)
                for (i in 0 until count) {
                    pos[i * 2] = run.positions[i * 2] * density
                    pos[i * 2 + 1] = run.positions[i * 2 + 1] * density
                }
                var from = 0
                while (from < count) {
                    val color = run.ink(from, inks, defaultArgb)
                    var to = from + 1
                    while (to < count && run.ink(to, inks, defaultArgb) == color) to++
                    paint.color = color
                    canvas.drawGlyphs(run.glyphIds, from, pos, from * 2, to - from, font, paint)
                    if (run.decorations != 0 && run.advances.size == count) {
                        val baseline = (line.originY + line.baseline) * density
                        drawDecorations(canvas, run, from, to, baseline, fontSizePx, density, color)
                    }
                    from = to
                }
            }
        }
        return true
    }

    private fun ExglWire.GlyphRun.ink(glyph: Int, inks: TreeMap<Int, Int>?, paragraph: Int): Int {
        if (inks == null || sourceStarts.size != glyphIds.size) return paragraph
        // An ellipsis stands for no text and takes the color beside it.
        val at = if (sourceStarts[glyph] < sourceEnds[glyph]) glyph else if (glyph > 0) glyph - 1 else 1
        return if (at < sourceStarts.size) inks.higherEntry(sourceStarts[at])?.value ?: paragraph else paragraph
    }

    private fun drawDecorations(
        canvas: Canvas, run: ExglWire.GlyphRun, from: Int, to: Int,
        baseline: Float, fontSizePx: Float, density: Float, color: Int,
    ) {
        var minX = Float.POSITIVE_INFINITY
        var maxX = Float.NEGATIVE_INFINITY
        for (i in from until to) {
            val x0 = run.positions[i * 2] * density
            val adv = run.advances[i] * density
            minX = min(minX, min(x0, x0 + adv))
            maxX = max(maxX, max(x0, x0 + adv))
        }
        if (maxX <= minX) return
        val thickness = max(1f, round(fontSizePx / 16f))
        decoPaint.color = color
        if ((run.decorations and ExglWire.DECO_UNDERLINE) != 0) {
            val uy = baseline + max(1.8f * density, fontSizePx * 0.12f)
            canvas.drawRect(minX, uy, maxX, uy + thickness, decoPaint)
        }
        if ((run.decorations and ExglWire.DECO_LINE_THROUGH) != 0) {
            val sy = baseline - fontSizePx * 0.30f
            canvas.drawRect(minX, sy, maxX, sy + thickness, decoPaint)
        }
    }

    /**
     * A glyph shows the run that holds its first byte, so a space collapsed across two runs belongs
     * to the first. The room up to the next glyph, such as letter spacing, belongs to the glyph before it.
     * A combining mark has no room of its own and may sit before the letter it marks.
     */
    private fun drawBackgrounds(
        canvas: Canvas, doc: ExglWire.DecodedDocument, runs: TreeMap<Int, Int>, density: Float,
    ) {
        // The surface would show through where two antialiased edges meet between pixels.
        decoPaint.isAntiAlias = false
        for (line in doc.lines) {
            var left = 0f
            var lastX = 0f
            var lastEnd = 0f
            decoPaint.color = 0
            fun fillTo(nextX: Float) {
                // Negative spacing can place the next glyph behind the current one.
                val right = if (nextX <= lastX) lastEnd else nextX
                if (decoPaint.color == 0 || right <= left) return
                canvas.drawRect(
                    left * density, line.originY * density, right * density,
                    (line.originY + line.height) * density, decoPaint,
                )
            }
            for (run in line.runs) {
                for (i in run.sourceStarts.indices) {
                    if (run.advances[i] == 0f) continue
                    val start = run.sourceStarts[i]
                    // An ellipsis has no source.
                    val color = if (start < run.sourceEnds[i]) runs.higherEntry(start)?.value ?: 0 else 0
                    val x = run.positions[i * 2]
                    if (color != decoPaint.color) {
                        fillTo(x)
                        decoPaint.color = color
                        left = x
                    }
                    lastX = x
                    lastEnd = x + run.advances[i]
                }
            }
            fillTo(line.originX + line.used)
        }
        decoPaint.isAntiAlias = true
    }

    private fun resolveApi31Font(faceKey: String): Font? {
        if (Build.VERSION.SDK_INT < 31) return null
        if (fontCache.containsKey(faceKey)) return fontCache[faceKey]
        val resolved = try {
            if (faceKey.startsWith("stack:") || faceKey.startsWith("family:") || faceKey.startsWith("asset:")) {
                fontRegistry?.resolveApi31Font(faceKey)
            } else if (faceKey.startsWith("/")) {
                val queryIdx = faceKey.indexOf('?')
                val basePart = if (queryIdx > 0) faceKey.substring(0, queryIdx) else faceKey
                val axesSpec = if (queryIdx > 0) faceKey.substring(queryIdx + 1) else ""
                val hash = basePart.lastIndexOf('#')
                val path = if (hash > 0) basePart.substring(0, hash) else basePart
                val ttc = if (hash > 0) basePart.substring(hash + 1).toIntOrNull() ?: 0 else 0
                val file = File(path)
                if (file.canRead()) {
                    if (axesSpec.isNotEmpty()) {
                        try {
                            val builder = Font.Builder(file).setTtcIndex(ttc)
                            val axes = FontVariationAxis.fromFontVariationSettings(axesSpec)
                            if (axes != null && axes.isNotEmpty()) {
                                builder.setFontVariationSettings(axes)
                            }
                            builder.build()
                        } catch (_: Throwable) {
                            Font.Builder(file).setTtcIndex(ttc).build()
                        }
                    } else {
                        Font.Builder(file).setTtcIndex(ttc).build()
                    }
                } else {
                    null
                }
            } else {
                val wantWeight = if (faceKey.contains(":bold")) FontStyle.FONT_WEIGHT_BOLD else FontStyle.FONT_WEIGHT_NORMAL
                val wantSlant = if (faceKey.contains(":italic")) FontStyle.FONT_SLANT_ITALIC else FontStyle.FONT_SLANT_UPRIGHT
                val wantMono = faceKey.startsWith("monospace")
                val wantSerif = faceKey.startsWith("serif")
                val fonts = SystemFonts.getAvailableFonts()
                var best: Font? = null
                var bestScore = Int.MAX_VALUE
                for (f in fonts) {
                    val name = f.file?.name?.lowercase() ?: continue
                    val familyPenalty = when {
                        wantMono && !name.contains("mono") -> 2000
                        wantSerif && !name.contains("serif") -> 2000
                        !wantMono && !wantSerif && (name.contains("mono") || name.contains("serif")) -> 500
                        else -> 0
                    }
                    val st = f.style
                    val score = familyPenalty +
                        kotlin.math.abs(st.weight - wantWeight) +
                        if (st.slant == wantSlant) 0 else 400
                    if (score < bestScore) {
                        bestScore = score
                        best = f
                    }
                }
                best
            }
        } catch (_: Throwable) {
            null
        }
        fontCache[faceKey] = resolved
        return resolved
    }

    companion object {
        /** A glyph at a point: its bytes in the source, its middle and whether the point is on its line. */
        class GlyphHit(val start: Int, val end: Int, val middle: Float, val onLine: Boolean)

        /** The glyph nearest to a point (in dp), on the line nearest to it. */
        fun hitTestGlyph(doc: ExglWire.DecodedDocument, xDp: Float, yDp: Float): GlyphHit? {
            val line = doc.lines.minByOrNull { max(it.originY - yDp, yDp - it.originY - it.height).coerceAtLeast(0f) } ?: return null
            var best: GlyphHit? = null
            var bestDist = Float.POSITIVE_INFINITY
            for (run in line.runs) {
                for (i in run.sourceStarts.indices) {
                    val lo = run.positions[i * 2]
                    val hi = lo + run.advances[i]
                    val d = max(lo - xDp, xDp - hi).coerceAtLeast(0f)
                    // A combining mark has no room of its own.
                    if (hi <= lo || d >= bestDist) continue
                    bestDist = d
                    val onLine = xDp >= line.originX && xDp <= line.originX + line.used
                    best = GlyphHit(run.sourceStarts[i], run.sourceEnds[i], (lo + hi) / 2, onLine)
                }
            }
            return best
        }

        /**
         * Put the box (in dp) of the glyphs for the character at [byte] into [out], or of the last ones
         * before it. Returns the byte where their source ends.
         */
        fun boxAround(doc: ExglWire.DecodedDocument, byte: Int, out: RectF): Int {
            var start = -1
            var end = -1
            out.setEmpty()
            for (line in doc.lines) {
                for (run in line.runs) {
                    for (i in run.sourceStarts.indices) {
                        val from = run.sourceStarts[i]
                        if (from < start || from > byte || from == run.sourceEnds[i]) continue
                        val lo = run.positions[i * 2]
                        val hi = lo + run.advances[i]
                        val joins = from == start
                        out.set(
                            if (joins) min(out.left, lo) else lo, line.originY,
                            if (joins) max(out.right, hi) else hi, line.originY + line.height,
                        )
                        start = from
                        end = run.sourceEnds[i]
                    }
                }
            }
            return end
        }

        /** Visual selection highlight rectangles (in dp) covering `[startByte, endByte)`. */
        fun selectionRects(doc: ExglWire.DecodedDocument, startByte: Int, endByte: Int): List<RectF> {
            if (startByte >= endByte || doc.lines.isEmpty()) return emptyList()
            val rects = ArrayList<RectF>()
            for (line in doc.lines) {
                val glyphs = ArrayList<Triple<Float, Float, Boolean>>()
                for (run in line.runs) {
                    for (i in run.sourceStarts.indices) {
                        val s0 = run.sourceStarts[i]
                        val x0 = run.positions[i * 2]
                        val x1 = x0 + run.advances[i]
                        // Hit testing and paint assign a collapsed space to the same link.
                        val selected = s0 < run.sourceEnds[i] && s0 in startByte until endByte
                        if (x0 != x1) glyphs.add(Triple(min(x0, x1), max(x0, x1), selected))
                    }
                }
                glyphs.sortBy { it.first }
                var open: RectF? = null
                for ((lo, hi, selected) in glyphs) {
                    val rect = open
                    // Letter spacing between two selected glyphs is selected too.
                    if (!selected) open = null
                    else if (rect != null) rect.right = max(rect.right, hi)
                    else open = RectF(lo, line.originY, hi, line.originY + line.height).also { rects.add(it) }
                }
            }
            return rects
        }
    }
}
