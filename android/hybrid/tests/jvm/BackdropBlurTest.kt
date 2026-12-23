package exact.android

import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.abs

/** Which canvas records each `progressive-blur` box, where it lies there, and how strong it is. */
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
        requireEquals(5f to 40f, blur.origin(scene, scene.nodes[2]!!, 0), "a box on the page")
        requireEquals(4f to 8f, blur.origin(scene, scene.nodes[5]!!, 3), "a box in the sheet")

        for (deviation in listOf(4f, 16f, 100f)) {
            val drawn = 0.57735f * blur.platformRadius(deviation) + 0.5f
            if (abs(drawn - deviation) > 0.01f) throw AssertionError("$deviation blurs like $drawn")
        }

        blur.applyTail(tail(5 to 16f), whole = false)
        requireEquals(emptyList<Int>(), ids(0), "a box whose radius went to zero")
        blur.applyTail(ByteBuffer.allocate(0), whole = true)
        requireEquals(emptyList<Int>(), ids(3), "a whole delta without the tail")
        println("BackdropBlurTest passed")
    }
}
