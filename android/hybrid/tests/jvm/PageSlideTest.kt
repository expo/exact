package exact.android

import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder

/** Pages slide when they open and close without a finger, on changes that the engine sent. */
object PageSlideTest {
    private const val DENSITY = 2f
    private const val WIDTH = 390f * DENSITY
    private const val HEIGHT = 796f * DENSITY
    private const val WAY = 30f * DENSITY

    private fun same(expected: Any?, actual: Any?, label: String) {
        if (expected != actual) throw AssertionError("$label: expected <$expected>, got <$actual>")
    }

    private class Host {
        val scene = SceneState()
        val back = PredictiveBackController()
        var left: SceneNode? = null

        init {
            scene.beforeRemovals = { left = back.leavingPage(scene, it, DENSITY)?.also { page -> same(true, page.children.isNotEmpty(), "still whole") } }
        }

        fun change(delta: ByteArray, now: Long, still: Boolean = false): Boolean {
            left = null
            scene.applyDelta(delta)
            back.onSceneUpdated(scene, false, now)
            return back.onPagesChanged(scene, still, DENSITY, WIDTH, HEIGHT, now)
        }

        val moves get() = if (!back.sliding) "cut" else if (back.outgoingNodeId == 0) "close" else "open"
        fun frame() = back.currentFrame(WIDTH, HEIGHT, DENSITY)!!
        fun top() = scene.entries.single { it.selected && scene.nodes[it.nodeId]?.isCovered == false }.nodeId
    }

    @JvmStatic
    fun main(args: Array<String>) {
        val buf = ByteBuffer.wrap(File(args.single()).readBytes()).order(ByteOrder.LITTLE_ENDIAN)
        fun field() = ByteArray(buf.int).also { buf.get(it) }
        val steps = ArrayList<Triple<String, String, ByteArray>>()
        while (buf.hasRemaining()) steps.add(Triple(field().decodeToString(), field().decodeToString(), field()))

        // Every step ends the motion of the one before, and plays its own from the start.
        val quick = Host()
        val calm = Host()
        for ((i, step) in steps.withIndex()) {
            val (name, moves, delta) = step
            val now = 1000L + i * 50
            // An earlier tap on Back has no swipe behind it, and its change arrives before it settles.
            if (name == "back" && i % 2 == 1) quick.back.onInvoked()
            same(moves != "cut", quick.change(delta, now), "$i $name moves")
            same(moves, quick.moves, "$i $name")
            same(false, calm.change(delta, now, still = true), "$i $name moves with less motion")
            if (moves == "cut") continue
            same(moves == "close", quick.left != null, "$i $name keeps the page that leaves")
            check(quick, now, closing = moves == "close")
            quick.back.stepAnimation(now + 40)
        }

        // A page that left while nothing could move does not slide later.
        val late = Host()
        steps.take(3).forEach { late.change(it.third, 1000L) }
        late.change(steps[3].third, 2000L, still = true)
        same(false, late.back.onPagesChanged(late.scene, false, DENSITY, WIDTH, HEIGHT, 2010L), "a late slide")

        // A page that is already under a finger, and one that waits for a key to come up, stay as they are.
        for (edge in listOf(ExactPredictiveBack.EDGE_LEFT, android.window.BackEvent.EDGE_NONE)) {
            val held = Host()
            steps.take(3).forEach { held.change(it.third, 1000L) }
            held.back.onStarted(held.scene, edge, 0f, false, false)
            same(false, held.back.sliding, "a slide under the finger")
            held.back.onProgressed(0.5f, edge, 0f)
            same(true, held.back.onInvoked() > 0L, "Back commits")
            val swiped = edge == ExactPredictiveBack.EDGE_LEFT
            same(!swiped, held.change(steps[3].third, 2000L), "the page slides after a key")
            same(!swiped, held.left != null, "the picture after a key")
        }

        // A field that appears in a page is a view of its own, so the page stops.
        val typing = Host()
        steps.take(2).forEach { typing.change(it.third, 1000L) }
        typing.scene.nodes[typing.scene.nodes[typing.top()]!!.children.first()]!!.kind = KIND_FIELD
        typing.back.onSceneUpdated(typing.scene, false, 1010L)
        same(false, typing.back.isActive, "a page with a field moves")
        println("PageSlideTest passed")
    }

    /** From one page to the other: the old one fades before the new one shows, and both go the same way. */
    private fun check(host: Host, start: Long, closing: Boolean) {
        fun ExactPredictiveBack.StackFrame.pages(): List<Float> {
            val upper = listOf(outgoingTxPx, outgoingAlpha)
            val lower = listOf(incomingTxPx, incomingAlpha)
            return if (closing) upper + lower else lower + upper
        }
        val way = if (closing) -WAY else WAY
        same(true, host.back.isIncomingNode(host.scene.entries.single { it.nodeId == if (closing) host.top() else beneath(host) }.nodeId), "page beneath")
        same(listOf(0f, 1f, way, 0f), host.frame().pages().map { it + 0f }, "start")
        var last = host.frame().pages()
        for (ms in 20..280 step 20) {
            same(true, host.back.stepAnimation(start + ms), "$ms ms")
            // A change that leaves the pages in place does not disturb them.
            host.back.onSceneUpdated(host.scene, false, start + ms)
            val now = host.frame().pages()
            val (old, oldAlpha, new, newAlpha) = now
            same(true, old / way < last[0] / way && new / way < last[2] / way && new / way > 0f, "$ms ms: both pages move on")
            same(true, oldAlpha == 0f || newAlpha == 0f, "$ms ms: one page shows")
            same(true, oldAlpha <= last[1] && newAlpha >= last[3], "$ms ms: fades")
            last = now
        }
        same(true, last[3] > 0.8f, "the new page shows")
        // Go back, so that the next change interrupts the motion half way.
        same(true, host.back.stepAnimation(start), "back to the start for the next step")
    }

    private fun beneath(host: Host): Int {
        val top = host.scene.entries.single { it.nodeId == host.top() }
        return host.scene.entries.filter { it.selected && it.order < top.order }.maxBy { it.order }.nodeId
    }
}
