package exact.android

import android.graphics.Canvas
import android.graphics.Matrix
import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder

/** Shared elements fly between their places, on changes that the engine sent. */
object SharedElementsTest {
    private const val RED = 0xFFFF0000.toInt()
    private const val BLUE = 0xFF0000FF.toInt()

    /** Set a field that only the test's double has. */
    private fun double(type: String, field: String, value: Any) = Class.forName(type).getField(field).set(null, value)
    private fun along(part: Double) = double("exact.android.LayoutNative", "part", part)
    private fun animations(on: Boolean) = double("android.animation.ValueAnimator", "enabled", on)

    private fun same(expected: Any?, actual: Any?, label: String) {
        if (expected != actual) throw AssertionError("$label: expected <$expected>, got <$actual>")
    }

    @JvmStatic
    fun main(args: Array<String>) {
        val buf = ByteBuffer.wrap(File(args.single()).readBytes()).order(ByteOrder.LITTLE_ENDIAN)
        fun field() = ByteArray(buf.int).also { buf.get(it) }
        val scene = SceneState()
        var step = ""
        fun change(expected: String, part: Double = 0.0) {
            step = field().decodeToString()
            same(expected, step, "step")
            along(part)
            scene.applyDelta(field())
        }
        fun frame(part: Double) {
            along(part)
            scene.layoutMotion.doFrame(0)
        }
        fun named(testId: String) = scene.nodes.values.single { it.testId == testId && !isCovered(scene, it) }

        /** The boxes in the air, with the corner and the background that each has now. */
        fun air(): List<String> {
            val out = ArrayList<String>()
            val canvas = Canvas()
            scene.shared.draw(scene, canvas, 1f) { node, width, height ->
                same(true, scene.shared.hides(node), "$step draws the element once")
                val m = FloatArray(9)
                Matrix().also { canvas.getMatrix(it) }.getValues(m)
                val scale = m[Matrix.MSCALE_X]
                val box = listOf(m[Matrix.MTRANS_X], m[Matrix.MTRANS_Y], width * scale, height * scale, node.radiusTL * scale)
                out.add(box.joinToString(" ") { Math.round(it).toString() } + " " + Integer.toHexString(node.bgColor))
            }
            return out
        }

        change("start")
        same(emptyList<String>(), air(), "nothing flies at the start")

        // The third card is 160 down the list. Its page has the picture at the top.
        change("card-2")
        same(listOf("0 160 100 80 10 ffff0000"), air(), "the picture starts as the card")
        frame(0.5)
        same(listOf("0 80 245 140 5 ff800080"), air(), "half way")
        val picture = named("photo")
        same(BLUE to 0f, picture.bgColor to picture.radiusTL, "drawing leaves the element as it is")

        // Back turns it round from where it is. The change is the first moment of the way back.
        change("back")
        same(listOf("0 80 245 140 5 ff800080"), air(), "Back starts from the same place")
        frame(0.5)
        same(listOf("0 120 173 110 8 ffc00040"), air(), "half way back")
        frame(1.0)
        same(emptyList<String>(), air(), "the card has landed")
        same(false, scene.shared.hides(named("card-2")), "the card shows in its place")
        same(RED, named("card-2").bgColor, "with its own colour")

        // Nothing flies to a card that has left the window of the list.
        change("card-2")
        frame(1.0)
        named("photo").let { same(false, it.animatingLayout, "the page has landed") }
        val list = scene.nodes.values.single { it.testId == "list" }
        list.scrollY = 300f
        change("back")
        same(emptyList<String>(), air(), "the card is out of view")
        list.scrollY = 0f

        // With animations off, each change is complete at once.
        animations(false)
        change("card-1", 0.5)
        same(emptyList<String>(), air(), "no flight with animations off")
        change("back", 0.5)
        same(emptyList<String>(), air(), "no flight back")
        animations(true)

        // On one screen a box takes the place of another.
        change("open")
        same(emptyList<String>(), air(), "another page shares nothing")
        change("box")
        same(listOf("0 0 100 100 0 ffff0000"), air(), "the box starts small")
        frame(0.5)
        same(listOf("0 0 200 200 0 ff800080"), air(), "the box half way")
        change("box")
        same(listOf("0 0 200 200 0 ff800080"), air(), "the box turns round")
        scene.shared.land(scene)
        same(emptyList<String>(), air(), "a landed box flies no more")
        change("back")
        change("card-3")
        same(1, air().size, "the next flight")
        scene.shared.clear()
        same(emptyList<String>(), air(), "cleared")
        change("back")
        same(false, buf.hasRemaining(), "steps left over")
        println("SharedElementsTest passed")
    }

    private fun isCovered(scene: SceneState, node: SceneNode): Boolean {
        var at: SceneNode? = node
        while (at != null) {
            if (at.isCovered) return true
            at = scene.nodes[at.parentId]
        }
        return false
    }
}
