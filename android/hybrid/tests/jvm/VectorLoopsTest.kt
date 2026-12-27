package exact.android

// Draws the frames of an app whose SVG has loops, and compares each with the frame of an app that
// writes out the same shapes. `vectors.rs` writes both.
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.DashPathEffect
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Path
import android.graphics.Rect
import android.graphics.RectF
import java.io.File
import java.io.InputStream
import java.nio.ByteBuffer
import java.nio.ByteOrder

// What the renderer needs of the app around it.
internal const val VECTOR_TAIL_MAGIC = 0x45585643
internal const val MOTION_TRANSACTION = false
internal var clock = 0L

class SceneNode(val generation: Int)

class SceneState {
    val still = false
    internal var landed: (() -> Unit)? = null
    val nodes = HashMap<Int, SceneNode>()
    val generation = 1
    internal var vectorTailHook: ((ByteBuffer, (Int) -> Unit) -> Unit)? = null
    internal var vectorClearHook: (() -> Unit)? = null
    internal var vectorRemoveHook: ((Int) -> Unit)? = null
    fun markEnclosingRowDirty(@Suppress("UNUSED_PARAMETER") id: Int) = Unit
}

internal class ReleaseFiles(private val catalogue: File) {
    fun open(@Suppress("UNUSED_PARAMETER") name: String): InputStream = catalogue.inputStream()
}

/** Each painted path under the transforms and layers around it. */
private class Recorder(private val hardware: Boolean) : Canvas() {
    val drawn = ArrayList<String>()
    private val around = ArrayList<String>()

    override fun isHardwareAccelerated() = hardware
    override fun save(): Int = around.size.also { around.add("") }
    override fun restoreToCount(count: Int) {
        while (around.size > count) around.removeAt(around.size - 1)
    }
    override fun concat(matrix: Matrix?) {
        around.add(FloatArray(9).also { matrix!!.getValues(it) }.toList().toString())
    }
    override fun saveLayerAlpha(bounds: RectF?, alpha: Int): Int = around.size.also { around.add("layer $alpha") }
    override fun drawBitmap(bitmap: Bitmap, from: Rect?, to: Rect, paint: Paint?) {
        drawn += "a picture"
    }
    override fun drawPath(path: Path, paint: Paint) {
        val points = Path::class.java.getField("points").get(path)
        val radius = Path::class.java.getField("radius").get(path)
        val look = if (paint.style == Paint.Style.FILL) "fill" else {
            val effect = paint.pathEffect?.let { DashPathEffect::class.java.getField("dashes").get(it) }
            "stroke ${paint.strokeWidth} $effect"
        }
        drawn += "$points $radius ${Integer.toHexString(paint.color)} $look in ${around.filter { it != "" }}"
    }
}

private class App(private val dir: File, private val name: String) {
    private val scene = SceneState()
    private val renderer = ExactVectorRenderer(ReleaseFiles(File(dir, "$name-baked"))).also { it.attach(scene) }
    private var node = 0
    val moves get() = renderer.moves

    fun show(state: Int) = apply {
        var dirty = 0
        val tail = ByteBuffer.wrap(File(dir, "$name-tail$state").readBytes()).order(ByteOrder.LITTLE_ENDIAN)
        scene.vectorTailHook!!(tail) { node = it; dirty++ }
        check(dirty == 1 && !tail.hasRemaining()) { "$name $state: one drawing changes, and the reader takes its table" }
    }

    fun step(now: Long) = renderer.step(scene, now, true)

    /** The renderer keeps the picture of a small drawing for a hardware canvas alone. */
    fun drawn(hardware: Boolean = true) = Recorder(hardware).also { renderer.draw(it, node, 24f, 24f, 1f, -1, -1) }.drawn
}

private fun same(expected: Any?, actual: Any?, label: String) {
    if (expected != actual) throw AssertionError("$label: expected\n$expected\ngot\n$actual")
}

/** A list of three rings turns round while the offset of `b` moves from 0 to 8 in one second. */
private fun moves(dir: File) {
    val app = App(dir, "moving").show(0)
    val phases = { app.drawn().map { it.substringAfter(" from ").substringBefore(" in ") } }
    same(listOf("0.0", "1.0", "2.0"), phases(), "the first frame")
    clock = 100
    app.show(1)
    same(true, app.moves, "a new offset is on its way")
    for ((now, runs, offset) in listOf(Triple(100L, true, "0.0"), Triple(600L, true, "4.0"), Triple(1100L, false, "8.0"))) {
        clock = now
        same(runs, app.step(now), "moves at $now")
        same(listOf("2.0", "1.0", offset), phases(), "the offsets at $now")
    }
    clock = 2000
    app.show(2)
    same(false, app.moves, "a new ring shows its first offset at once")
    same(listOf("5.0", "2.0", "1.0"), phases(), "the ring that left")
}

fun main(args: Array<String>) {
    val dir = File(args[0])
    val states = args[1].toInt()
    val app = App(dir, "loops")
    var before: List<String>? = null
    for (state in 0 until states) {
        val drawn = app.show(state).drawn()
        same(App(dir, "still$state").show(0).drawn(hardware = false), drawn, "state $state")
        check(drawn != before) { "each state differs from the one before" }
        before = drawn
    }
    moves(dir)
    val plain = App(dir, "plain")
    val dots = List(2) { state -> plain.show(state).drawn() }
    same(listOf(List(2) { dots[0][0] }, List(3) { dots[0][0] }), dots, "equal dots")
    same(false, dots[0][0] == "a picture", "a kept picture, which could show an old list")
    println("every state matches")
}
