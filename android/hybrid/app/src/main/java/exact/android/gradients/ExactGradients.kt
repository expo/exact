package exact.android

import android.graphics.Canvas
import android.graphics.ComposeShader
import android.graphics.LinearGradient
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.PorterDuff
import android.graphics.RadialGradient
import android.graphics.Shader
import java.nio.ByteBuffer
import kotlin.math.hypot

internal const val EXACT_GRADIENTS_ENABLED: Boolean = true

/** A scene keeps one shader per gradient background at its last painted size. */
internal class ExactGradients {
    /**
     * One layer, with its points as fractions of the box. A radial one starts at its centre and ends at the centre
     * plus both radii.
     */
    internal class Layer(
        private val radial: Boolean,
        private val startX: Float,
        private val startY: Float,
        private val endX: Float,
        private val endY: Float,
        private val positions: FloatArray,
        private val colors: IntArray,
    ) {
        val painted = colors.any { (it ushr 24) != 0 }
        val isOpaque = colors.all { (it ushr 24) == 0xFF }

        fun sameSpec(other: Layer): Boolean =
            radial == other.radial &&
                startX == other.startX &&
                startY == other.startY &&
                endX == other.endX &&
                endY == other.endY &&
                positions.contentEquals(other.positions) &&
                colors.contentEquals(other.colors)

        fun shader(w: Float, h: Float): Shader {
            if (!radial) return LinearGradient(startX * w, startY * h, endX * w, endY * h, colors, positions, Shader.TileMode.CLAMP)
            // A circle of radius 1 becomes the ellipse. One without an area paints its last colour.
            val place = Matrix().apply {
                setScale(maxOf((endX - startX) * w, 1e-3f), maxOf((endY - startY) * h, 1e-3f))
                postTranslate(startX * w, startY * h)
            }
            return RadialGradient(0f, 0f, 1f, colors, positions, Shader.TileMode.CLAMP).apply { setLocalMatrix(place) }
        }

        /** The colour at the middle of the bottom edge, or at the end of a line that runs up or down. */
        fun bottomColor(): Int {
            if (!radial) return if (endY < startY) colors.first() else colors.last()
            val at = hypot((0.5f - startX) / (endX - startX), (1f - startY) / (endY - startY))
            val next = positions.indexOfFirst { it >= at }
            if (next <= 0) return if (next == 0) colors.first() else colors.last()
            val part = (at - positions[next - 1]) / (positions[next] - positions[next - 1])
            fun mix(shift: Int): Int {
                val from = colors[next - 1] ushr shift and 0xFF
                return (from + ((colors[next] ushr shift and 0xFF) - from) * part).toInt() shl shift
            }
            return mix(24) or mix(16) or mix(8) or mix(0)
        }
    }

    /** The [layers] of a background, the bottom one first. */
    internal class Entry(val layers: List<Layer>) {
        val isOpaque = layers.any { it.isOpaque }
        val painted = layers.any { it.painted }
        var cachedShader: Shader? = null
        var cachedW: Float = -1f
        var cachedH: Float = -1f

        fun changesCoverage(previous: Entry?): Boolean =
            isOpaque != (previous?.isOpaque == true) || painted != (previous?.painted == true)

        fun sameSpec(other: Entry): Boolean =
            layers.size == other.layers.size && layers.indices.all { layers[it].sameSpec(other.layers[it]) }

        fun shaderFor(wPx: Float, hPx: Float): Shader {
            val existing = cachedShader
            if (existing != null && cachedW == wPx && cachedH == hPx) return existing
            val created = layers.map { it.shader(wPx, hPx) }.reduce { below, above ->
                ComposeShader(below, above, PorterDuff.Mode.SRC_OVER)
            }
            cachedShader = created
            cachedW = wPx
            cachedH = hPx
            return created
        }
    }

    private var entries = HashMap<Int, Entry>(16)
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }

    fun clear() {
        entries.clear()
        paint.shader = null
    }

    fun removeNode(id: Int) {
        entries.remove(id)
    }

    fun hasGradient(id: Int): Boolean = entries.isNotEmpty() && entries.containsKey(id)

    fun backdrop(id: Int): BackdropGradient? = if (entries.isEmpty()) null else entries[id]?.takeIf { it.painted }

    fun isOpaque(id: Int): Boolean = entries.isNotEmpty() && entries[id]?.isOpaque == true

    fun isPainted(id: Int): Boolean = entries.isNotEmpty() && entries[id]?.painted == true

    /** The colour at the bottom of a node on [surface], which is opaque or transparent. */
    fun bottomColor(id: Int, surface: Int): Int {
        val entry = entries[id] ?: return surface
        if (surface == 0 && !entry.isOpaque) return surface
        return entry.layers.fold(surface) { below, layer ->
            val top = layer.bottomColor()
            val alpha = top ushr 24
            fun mix(shift: Int) =
                (((top ushr shift and 0xFF) * alpha + (below ushr shift and 0xFF) * (255 - alpha)) / 255) shl shift
            (0xFF shl 24) or mix(16) or mix(8) or mix(0)
        }
    }

    /** Goes on with the gradient of [node], from [above] pixels over it to [end], both from its top. */
    fun drawBeyond(canvas: Canvas, node: SceneNode, density: Float, above: Int, end: Int) {
        val width = node.width * density
        val height = node.height * density
        if (above <= 0 && end <= height) return
        val paint = paintFor(node.id, width, height) ?: return
        // An opaque gradient can lie under the node, and fills its round corners and its cut last row.
        val under = isOpaque(node.id)
        val y = node.radiiY
        val upper = if (under) maxOf(y?.get(0) ?: node.radiusTL, y?.get(1) ?: node.radiusTR) * density else 0f
        val lower = if (under) maxOf(y?.get(3) ?: node.radiusBL, y?.get(2) ?: node.radiusBR) * density + 1f else 0f
        if (above > 0) canvas.drawRect(0f, -above.toFloat(), width, upper, paint)
        if (end > height) canvas.drawRect(0f, height - lower, width, end.toFloat(), paint)
        paint.shader = null
    }

    internal fun paintFor(id: Int, wPx: Float, hPx: Float): Paint? {
        if (entries.isEmpty() || wPx <= 0f || hPx <= 0f) return null
        val entry = entries[id] ?: return null
        paint.shader = entry.shaderFor(wPx, hPx)
        return paint
    }

    // A whole scene can reuse unchanged shaders. An omitted table means it has no gradients.
    fun applyTail(buf: ByteBuffer, scene: SceneState, whole: Boolean): Boolean {
        if (buf.remaining() < 4 || buf.getInt(buf.position()) != GRADIENT_TAIL_MAGIC) {
            if (whole) clear()
            return false
        }
        buf.int
        check(buf.remaining() >= 9) { "truncated EXGR gradient tail header" }
        val flags = buf.get().toInt() and 0xFF
        check(flags == (if (whole) 1 else 0)) { "invalid EXGR flags $flags for whole=$whole" }
        val remCount = buf.int
        check(remCount >= 0 && remCount <= buf.remaining() / 4) {
            "truncated EXGR removals: count=$remCount remaining=${buf.remaining()}"
        }
        val removed = IntArray(remCount) { buf.int }
        check(buf.remaining() >= 4) { "truncated EXGR upsert count" }
        val upsertCount = buf.int
        check(upsertCount >= 0 && upsertCount <= buf.remaining() / MIN_UPSERT_BYTES) {
            "truncated EXGR upserts: count=$upsertCount remaining=${buf.remaining()}"
        }
        val upsertIds = IntArray(upsertCount)
        val upsertEntries = arrayOfNulls<Entry>(upsertCount)
        for (i in 0 until upsertCount) {
            check(buf.remaining() >= 4) { "truncated EXGR upsert at index $i" }
            upsertIds[i] = buf.int
            val layers = ArrayList<Layer>(1)
            do {
                val more = readLayer(buf, layers)
            } while (more)
            upsertEntries[i] = Entry(layers)
        }

        val next = if (whole) HashMap<Int, Entry>(upsertCount) else entries
        var changed = false
        var coverageChanged = false
        for (id in removed) {
            val prev = next.remove(id) ?: continue
            changed = true
            scene.markEnclosingRowDirty(id)
            if (prev.painted) coverageChanged = true
        }
        for (i in 0 until upsertCount) {
            val id = upsertIds[i]
            val incoming = upsertEntries[i]!!
            val prev = entries[id]
            if (prev != null && prev.sameSpec(incoming)) {
                if (whole) next[id] = prev
            } else {
                changed = true
                next[id] = incoming
                scene.markEnclosingRowDirty(id)
                if (incoming.changesCoverage(prev)) coverageChanged = true
            }
        }
        entries = next
        if (coverageChanged && scene.trackAccessibilityChanges) {
            scene.axTopologyChanged = true
        }
        // A stop change can repaint a native backdrop without changing accessibility.
        return changed
    }

    private companion object {
        const val GRADIENT_TAIL_MAGIC = 0x45584752
        const val MAX_STOPS = 16
        const val MAX_LAYERS = 4
        const val MIN_UPSERT_BYTES = 4 + 16 + 1 + 2 * 8

        /** Bits beside the stop count. */
        const val RADIAL = 0x80
        const val MORE = 0x40

        /** Reads the next layer into [layers] and returns whether another one lies above it. */
        fun readLayer(buf: ByteBuffer, layers: ArrayList<Layer>): Boolean {
            check(layers.size < MAX_LAYERS && buf.remaining() >= 17) { "invalid EXGR layer ${layers.size}" }
            val (sx, sy, ex, ey) = FloatArray(4) { readFinite(buf) }
            val head = buf.get().toInt() and 0xFF
            val radial = head and RADIAL != 0
            check(!radial || ex >= sx && ey >= sy) { "invalid EXGR radii" }
            val stopCount = head and (RADIAL or MORE).inv()
            check(stopCount in 2..MAX_STOPS) { "invalid EXGR stop count $stopCount" }
            check(buf.remaining() >= stopCount * 8) {
                "truncated EXGR stops: count=$stopCount remaining=${buf.remaining()}"
            }
            val positions = FloatArray(stopCount)
            val colors = IntArray(stopCount)
            var prevAt = 0f
            for (s in 0 until stopCount) {
                val at = readFinite(buf)
                check(at in 0f..1f && at >= prevAt) { "invalid EXGR stop position $at (prev=$prevAt)" }
                prevAt = at
                positions[s] = at
                colors[s] = buf.int
            }
            layers.add(Layer(radial, sx, sy, ex, ey, positions, colors))
            return head and MORE != 0
        }

        fun readFinite(buf: ByteBuffer): Float {
            val v = buf.float
            check(v.isFinite()) { "non-finite EXGR gradient value" }
            return v
        }
    }
}

internal typealias BackdropGradient = ExactGradients.Entry

internal inline fun BackdropGradient.withPaint(paint: Paint, w: Float, h: Float, draw: () -> Unit) {
    paint.color = android.graphics.Color.WHITE
    paint.shader = shaderFor(w, h)
    try {
        draw()
    } finally {
        paint.shader = null
    }
}
