package exact.android

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.abs

/** Which canvas records each `progressive-blur` box, in which order, and how strong it is. */
object BackdropBlurTest {
    private fun requireEquals(expected: Any?, actual: Any?, label: String) {
        if (expected != actual) throw AssertionError("$label: expected <$expected>, got <$actual>")
    }

    private fun tail(vararg boxes: Pair<Int, Float>): ByteBuffer {
        val buf = ByteBuffer.allocate(8 + 8 * boxes.size).order(ByteOrder.LITTLE_ENDIAN)
        buf.putInt(0x45584242).putInt(boxes.size)
        for ((id, radius) in boxes) buf.putInt(id).putFloat(radius)
        buf.flip()
        return buf
    }

    private fun SceneState.add(id: Int, parent: Int, x: Float, y: Float) = SceneNode(id).also {
        it.parentId = parent
        it.x = x
        it.y = y
        it.width = 100f
        it.height = 50f
        nodes[id] = it
        nodes[parent]?.let { p -> p.children += id }
    }

    @JvmStatic
    fun main(args: Array<String>) {
        val scene = SceneState()
        scene.roots = intArrayOf(1)
        scene.add(1, 0, 0f, 0f)
        scene.add(2, 1, 5f, 40f)
        // A sheet declared inside the page draws on a canvas of its own, at that canvas's origin.
        scene.add(3, 1, 10f, 300f).flags = FLAG_DIALOG_ROOT
        scene.add(4, 3, 0f, 0f)
        scene.add(5, 3, 4f, 8f)
        val blur = scene.backdrops
        blur.applyTail(tail(2 to 16f, 5 to 16f, 9 to 16f), whole = true)

        fun ids(surface: Int) = blur.boxes(scene, surface).map { it.id }
        requireEquals(listOf(2), ids(0), "the page's boxes")
        requireEquals(listOf(5), ids(3), "the sheet's boxes")

        // The page paints 7 and then 2 over it, though the plan lists 2 first.
        scene.add(7, 1, 0f, 0f)
        blur.applyTail(tail(2 to 16f, 5 to 16f, 7 to 16f), whole = true)
        blur.await(scene, 0)
        val passes = List(3) {
            val painted = mutableListOf<Int>()
            blur.pass(400, 800) { canvas ->
                for (id in listOf(1, 7, 2, 6)) {
                    if (!blur.stopped && !blur.reaches(canvas, id, 100f, 50f)) painted += id
                }
            } to painted
        }
        requireEquals(listOf(7 to listOf(1), 2 to listOf(1, 7), 0 to listOf(1, 7, 2, 6)), passes, "passes")
        requireEquals(false, blur.reaches(Canvas(), 2, 100f, 50f), "a box outside a pass")

        for (deviation in listOf(4f, 16f, 100f)) {
            val drawn = 0.57735f * blur.platformRadius(deviation) + 0.5f
            if (abs(drawn - deviation) > 0.01f) throw AssertionError("$deviation blurs like $drawn")
        }

        // A box shorter than any blur: every band is whole in its first row and gone in its last.
        for (k in 0..3) {
            val pixels = Bitmap.createBitmap(1, 16, Bitmap.Config.ARGB_8888)
            Canvas(pixels).drawRect(0f, 0f, 1f, 16f, Paint().apply { shader = blur.mask(k, 16) })
            val shown = List(16) { pixels.getPixel(0, it) ushr 24 }
            requireEquals(true, shown.first() == 255 && shown.last() == 0, "band $k in $shown")
        }

        blur.applyTail(tail(5 to 16f), whole = false)
        requireEquals(emptyList<Int>(), ids(0), "a box whose radius went to zero")
        blur.applyTail(ByteBuffer.allocate(0), whole = true)
        requireEquals(emptyList<Int>(), ids(3), "a whole delta without the tail")
        println("BackdropBlurTest passed")
    }
}
