package exact.android

import android.graphics.BlendMode
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.LinearGradient
import android.graphics.RenderEffect
import android.graphics.RenderNode
import android.graphics.Shader
import android.os.Build
import java.nio.ByteBuffer
import kotlin.math.ceil

internal const val EXACT_BACKDROP_BLUR_ENABLED: Boolean = true

private const val BACKDROP_TAIL_MAGIC = 0x45584242

// Bands of growing radius, each masked to its own stripe, approximate a blur that is strongest at
// the top of the box and clear at its bottom. Band k reaches full strength above 1 - (k + 1) / BANDS
// of the height and fades out by 1 - k / BANDS.
private const val BANDS = 4

/**
 * `backgroundMaterial="progressive-blur"`: the scene drawn before a box, blurred under the box.
 * RenderEffect needs API 31; below it the box draws only its own paint.
 */
internal class ExactBackdropBlur {
    private class Entry(val radiusDp: Float) {
        val backdrop = RenderNode("backdrop")
        val bands = Array(BANDS) { RenderNode("backdrop-band") }
        var w = 0
        var h = 0
        var density = 0f
        var recorded = false
    }

    private var entries = HashMap<Int, Entry>(4)

    // A box and its ancestors draw directly: a cached ancestor would keep the pass that stops
    // before the box.
    private val blocked = HashSet<Int>()

    // While a box's backdrop is recorded, the pass stops at that box in paint order.
    private var stop = 0
    private var reached = false
    val recording: Boolean get() = stop != 0

    fun clear() {
        entries.clear()
        blocked.clear()
    }

    /** Replace the boxes with the list a delta carries. A whole delta without the tail has none. */
    fun applyTail(buf: ByteBuffer, whole: Boolean): Boolean {
        if (buf.remaining() < 4 || buf.getInt(buf.position()) != BACKDROP_TAIL_MAGIC) {
            if (!whole || entries.isEmpty()) return false
            clear()
            return true
        }
        buf.int
        check(buf.remaining() >= 4) { "truncated EXBB backdrop tail" }
        val count = buf.int
        check(count >= 0 && count <= buf.remaining() / 8) {
            "truncated EXBB entries: count=$count remaining=${buf.remaining()}"
        }
        val next = HashMap<Int, Entry>(count)
        repeat(count) {
            val id = buf.int
            val radius = buf.float
            check(radius.isFinite() && radius >= 0f) { "invalid EXBB radius $radius for node $id" }
            next[id] = entries[id]?.takeIf { it.radiusDp == radius } ?: Entry(radius)
        }
        entries = next
        return true
    }

    fun blocksCache(id: Int): Boolean = blocked.contains(id)

    /** The boxes one canvas draws: those in the dialog whose root is [surface], or on the page for 0. */
    fun boxes(scene: SceneState, surface: Int): List<SceneNode> = entries.keys.mapNotNull { id ->
        scene.nodes[id]?.takeIf { LiveRegionTracker.belongsToSurface(scene, it, surface) }
    }

    /**
     * Record, for each of the canvas's [boxes], the scene [drawBehind] draws before it and the
     * blurred bands over the box's rect. Not [live] (a predictive back preview) draws no blur.
     */
    fun prepare(
        scene: SceneState, surface: Int, viewW: Int, viewH: Int, density: Float, live: Boolean,
        drawBehind: (Canvas) -> Unit,
    ) {
        blocked.clear()
        val boxes = boxes(scene, surface)
        for (box in boxes) entries.getValue(box.id).recorded = false
        if (Build.VERSION.SDK_INT < 31 || !live || viewW < 1 || viewH < 1) return
        for (box in boxes) {
            var node: SceneNode? = box
            while (node != null && blocked.add(node.id)) node = scene.nodes[node.parentId]
        }
        for (box in boxes) {
            record(scene, surface, box, entries.getValue(box.id), viewW, viewH, density, drawBehind)
        }
    }

    private fun record(
        scene: SceneState, surface: Int, node: SceneNode, entry: Entry, viewW: Int, viewH: Int,
        density: Float, drawBehind: (Canvas) -> Unit,
    ) {
        val w = ceil(node.shownWidth * density).toInt()
        val h = ceil(node.shownHeight * density).toInt()
        if (w < 1 || h < 1) return
        entry.backdrop.setPosition(0, 0, viewW, viewH)
        val behind = entry.backdrop.beginRecording(viewW, viewH)
        stop = node.id
        reached = false
        try {
            drawBehind(behind)
        } finally {
            stop = 0
            entry.backdrop.endRecording()
        }
        val resized = entry.w != w || entry.h != h || entry.density != density
        val (x, y) = origin(scene, node, surface)
        for ((k, band) in entry.bands.withIndex()) {
            band.setPosition(0, 0, w, h)
            if (resized) band.setRenderEffect(bandEffect(k, entry.radiusDp * density, h))
            val canvas = band.beginRecording(w, h)
            canvas.translate(-x * density, -y * density)
            canvas.drawRenderNode(entry.backdrop)
            band.endRecording()
        }
        entry.w = w
        entry.h = h
        entry.density = density
        entry.recorded = true
    }

    /** Whether the pass being recorded has come to its box, so [id] and all after it stay out. */
    fun stopsAt(id: Int): Boolean {
        if (stop == 0) return false
        if (id == stop) reached = true
        return reached
    }

    /** Whether this frame draws a blur under [id], even when the box itself paints nothing. */
    fun drawn(id: Int): Boolean = stop == 0 && entries[id]?.recorded == true

    /** Draw the box's blurred backdrop at its origin, under its own paint. */
    fun draw(canvas: Canvas, id: Int) {
        val entry = entries[id] ?: return
        if (!canvas.isHardwareAccelerated) return
        for (band in entry.bands) canvas.drawRenderNode(band)
    }

    private fun bandEffect(k: Int, radiusPx: Float, h: Int): RenderEffect {
        val r = platformRadius(radiusPx * (k + 1) / BANDS)
        val blur = RenderEffect.createBlurEffect(r, r, Shader.TileMode.CLAMP)
        val mask = LinearGradient(
            0f, h * (1f - (k + 1f) / BANDS),
            0f, h * (1f - k.toFloat() / BANDS),
            Color.BLACK, Color.TRANSPARENT, Shader.TileMode.CLAMP,
        )
        return RenderEffect.createBlendModeEffect(blur, RenderEffect.createShaderEffect(mask), BlendMode.DST_IN)
    }

    /**
     * The authored radius is a standard deviation, as in CSS `blur()`. RenderEffect derives one from
     * its own radius as 0.57735 * r + 0.5.
     */
    fun platformRadius(deviation: Float): Float = ((deviation - 0.5f) / 0.57735f).coerceAtLeast(0.5f)

    /** The box's origin on the canvas of [surface], in dp, as drawNode translates to it. */
    fun origin(scene: SceneState, node: SceneNode, surface: Int): Pair<Float, Float> {
        var x = 0f
        var y = 0f
        var n: SceneNode = node
        while (n.id != surface) {
            x += n.shownX + scene.transforms.dx(n) + (scene.columnOf(n.id)?.colX ?: 0f)
            y += n.shownY + scene.transforms.dy(n)
            val parent = scene.nodes[n.parentId] ?: break
            if (parent.isScrollable) {
                x -= parent.scrollX
                y -= scene.shownScrollY(parent)
            }
            n = parent
        }
        return x to y
    }
}
