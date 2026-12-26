package exact.android

import android.graphics.Bitmap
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
        fun change(expected: String, part: Double = 0.0, still: Boolean = false) {
            step = field().decodeToString()
            same(expected, step, "step")
            along(part)
            // The last tail of these scenes. `motion(transition="none")` adds it.
            scene.applyDelta(if (still) field() + "TMXE".toByteArray() else field())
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
        val small = Bitmap.createBitmap(10, 8, Bitmap.Config.ARGB_8888)
        val large = Bitmap.createBitmap(39, 20, Bitmap.Config.ARGB_8888)
        same(small, scene.shared.picture(named("card-2"), small), "the card has its own image")
        change("card-2")
        same(listOf("0 160 100 80 10 ffff0000"), air(), "the picture starts as the card")
        same(small, scene.shared.picture(named("photo"), null), "the card's image until the page has its own")
        same(large, scene.shared.picture(named("photo"), large), "then the page's image")
        frame(0.5)
        same(listOf("0 80 245 140 5 ff800080"), air(), "half way")
        val picture = named("photo")
        same(BLUE to 0f, picture.bgColor to picture.radiusTL, "drawing leaves the element as it is")

        // Back turns it round from where it is. The change is the first moment of the way back.
        change("back")
        same(listOf("0 80 245 140 5 ff800080"), air(), "Back starts from the same place")
        frame(0.5)
        same(listOf("0 120 173 110 8 ffc00040"), air(), "half way back")
        same(large, scene.shared.picture(named("card-2"), small), "the sharper image on the way to a small box")
        frame(1.0)
        same(small, scene.shared.picture(named("card-2"), small), "the card's image where it lands")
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

        // A page that covers the flight carries it on.
        change("card-2")
        frame(0.5)
        change("again")
        same(listOf("0 80 245 140 5 ff800080"), air(), "the new page's picture starts from the flight")
        frame(1.0)
        change("back")
        frame(1.0)

        // A Back gesture let go of the page at half its size.
        scene.shared.held = floatArrayOf(0.5f, 20f, 30f)
        change("back")
        same(listOf("20 30 195 100 0 ff0000ff"), air(), "the picture starts from the page under the finger")
        frame(1.0)

        // An update that skips its transitions starts no flight, nor one out of a page that Back let go of.
        change("card-2", still = true)
        same(false to false, scene.shared.flying to named("photo").animatingLayout, "the picture is in its place")
        scene.shared.held = floatArrayOf(0.5f, 20f, 30f)
        change("back", still = true)
        same(false to false, scene.shared.flying to named("card-2").animatingLayout, "the card is in its place")
        same(null, scene.shared.held, "the page is let go")
        change("card-2")
        same(listOf("0 160 100 80 10 ffff0000"), air(), "the next update flies from the card")
        frame(1.0)
        change("back")
        frame(1.0)

        // A dialog has a window of its own.
        change("card-0")
        frame(1.0)
        named("photo").let { it.flags = it.flags or FLAG_DIALOG_ROOT }
        scene.shared.commit(scene, false)
        change("back")
        same(emptyList<String>(), air(), "nothing flies out of a dialog")

        // Two elements have one name, and another holds a field. A name moves on from an element that stays.
        change("still")
        change("flip")
        same(listOf("0 50 100 50 0 ffff0000"), air(), "only the tag flies")
        same(true, named("tagged").animatingLayout, "to the element that has its name now")
        frame(1.0)
        change("flip")
        val back = listOf("0 200 50 50 0 ff0000ff", "0 250 200 50 0 ff0000ff")
        same(back, air().sorted(), "back to the one that stayed, and to a box without a field")
        change("back")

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
