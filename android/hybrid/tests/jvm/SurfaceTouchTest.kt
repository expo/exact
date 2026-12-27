package exact.android

import android.view.MotionEvent
import android.view.TextureView
import android.view.View
import dev.exact.shell.ExactAppSurface
import dev.exact.shell.ExactWorldSurface

/** A finger on a GPU surface in a real canvas: a pressable page that scrolls, over another page. */
object SurfaceTouchTest {
    private const val PAGE = 3
    private const val TERMINAL = 30

    private class ExactActivity : android.app.Activity()

    private class Trial(pans: Int = 1) {
        private val pages = SlidingPagesTest::class.java.getDeclaredConstructor().apply { isAccessible = true }.newInstance()
        val canvas = field("canvas") as ExactCanvasView
        private val pressed = field("pressed") as List<*>
        private val heard = field("heard") as List<*>
        private val scene = canvas.scene
        private val page: SceneNode
        val surface: ExactAppSurface

        private fun field(name: String) =
            SlidingPagesTest::class.java.getDeclaredField(name).apply { isAccessible = true }.get(pages)

        private fun call(name: String) {
            SlidingPagesTest::class.java.getDeclaredMethod(name).apply { isAccessible = true }.invoke(pages)
        }

        init {
            call("open")
            canvas.cancelPredictiveBackImmediate(clearGestureFence = true)
            page = scene.nodes.getValue(PAGE)
            page.flags = FLAG_SCROLLS or FLAG_PRESSABLE
            page.contentHeight = 2000f
            page.hearsPointer = true
            val listener = object : ExactWorldSurface.Listener {
                override fun onReady() {}
                override fun onFailure(message: String) = error(message)
                override fun onRecord(json: String) {}
            }
            val row = ShownSurface(TERMINAL, scene.nodes.getValue(TERMINAL).generation, "terminal", byteArrayOf(), pans)
            surface = ExactAppSurface(ExactActivity(), "terminal", listener) {}
            canvas.surface = CanvasSurface(row, TextureView(canvas.context), canvas, listener).also {
                it.input = SurfaceInput(canvas, row, surface)
                canvas.setOnTouchListener(it.input)
            }
            scene.shownSurface = row
        }

        fun touch(action: Int, y: Int) {
            val event = MotionEvent.obtain(1L, 1L, action, 40f, y.toFloat(), 0)
            if (canvas.surface?.input?.onTouch(canvas, event) != true) canvas.onTouchEvent(event)
            event.recycle()
        }

        fun covers() {
            page.flags = page.flags or FLAG_COVERED
            canvas.onSceneUpdated()
            page.flags = page.flags and FLAG_COVERED.inv()
        }

        fun groupIsOneStop(): Boolean {
            page.flags = 0
            page.role = ROLE_GROUP
            page.label = "Shell"
            return CanvasAccessibility.exposes(scene, page)
        }

        fun holdsPress() = canvas.pressedId != 0 || canvas.ripple.targetId != 0

        fun expect(name: String, scrolled: Boolean, vararg events: String) {
            check(surface.events == events.asList()) { "$name: ${surface.events}" }
            check(pressed.isEmpty() && heard.isEmpty()) { "$name: the page heard $pressed $heard" }
            check(!holdsPress()) { "$name: the page holds a press" }
            check(page.scrollY > 0f == scrolled) { "$name: the page is at ${page.scrollY}" }
            check(!canvas.draggingScroll) { "$name: the page still drags" }
        }
    }

    private const val DOWN = "0/0 40.0,40.0"
    private const val CANCEL = "3/0 40.0,40.0"

    private fun interrupted(name: String, by: ExactCanvasView.(Trial) -> Unit) {
        for (pans in 0..1) Trial(pans).run {
            touch(MotionEvent.ACTION_DOWN, 40)
            canvas.by(this)
            touch(MotionEvent.ACTION_MOVE, 0)
            touch(MotionEvent.ACTION_UP, 0)
            expect(name, false, DOWN, CANCEL)
        }
    }

    @JvmStatic
    fun main(args: Array<String>) {
        Trial().run {
            touch(MotionEvent.ACTION_DOWN, 40)
            check(!holdsPress()) { "the page took a press" }
            touch(MotionEvent.ACTION_MOVE, 41)
            touch(MotionEvent.ACTION_UP, 41)
            expect("a tap", false, DOWN, "2/0 40.0,41.0", "1/0 40.0,41.0")
        }
        Trial().run {
            touch(MotionEvent.ACTION_DOWN, 40)
            for (y in listOf(10, 5, 0)) touch(MotionEvent.ACTION_MOVE, y)
            check(canvas.draggingScroll) { "the scroller lost the finger" }
            touch(MotionEvent.ACTION_UP, 0)
            expect("a scroll", true, DOWN, CANCEL)
        }
        interrupted("a back gesture") { onPredictiveBackStarted(0, 0f, false) }
        interrupted("the Back button") { onPredictiveBackInvoked() }
        interrupted("a dialog") { onSurfaceActivityChanged(false) }
        interrupted("a hidden window") {
            ExactCanvasView::class.java.getDeclaredMethod("onWindowVisibilityChanged", Int::class.java)
                .apply { isAccessible = true }.invoke(this, View.GONE)
        }
        interrupted("another page") { it.covers() }
        Trial().run {
            canvas.onPredictiveBackStarted(0, 0f, false)
            check(canvas.predictiveBack?.isActive == true) { "the page does not follow the finger" }
            touch(MotionEvent.ACTION_DOWN, 40)
            touch(MotionEvent.ACTION_MOVE, 0)
            canvas.cancelPredictiveBackImmediate(clearGestureFence = true)
            touch(MotionEvent.ACTION_UP, 0)
            expect("a touch during the back gesture", false)
            touch(MotionEvent.ACTION_DOWN, 40)
            touch(MotionEvent.ACTION_CANCEL, 40)
            expect("the next touch", false, DOWN, CANCEL)
        }
        check(!Trial().groupIsOneStop()) { "a named group hides the surface in it" }
        println("SurfaceTouchTest passed")
    }
}
