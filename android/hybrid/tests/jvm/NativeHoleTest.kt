package exact.android

import android.content.Context
import android.graphics.Canvas
import android.view.View
import android.widget.FrameLayout
import exact.android.NativeViewHostTest.addNode
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.abs
import kotlin.math.roundToInt

/** The hole in the canvas has the edges of the native view behind it, at positions between two pixels. */
internal object NativeHoleTest {
    private const val DENSITY = 2.625f
    private const val W = 400f
    private const val H = 700f

    private val context = Context().apply { resources.displayMetrics.density = DENSITY }
    private val root = FrameLayout(context)
    private val canvasView = ExactCanvasView(context).apply {
        setSizeForTest((W * DENSITY).toInt(), (H * DENSITY).toInt())
    }
    private val scene = SceneState()
    private val host: ExactNativeViewHost

    // A scroller 2 at a fractional place holds the view 3. The box 4 lies over both, in a page that fades.
    private val page = addNode(scene, 1, w = W, h = H, children = intArrayOf(2, 4))
    private val scroller = addNode(
        scene, 2, parentId = 1, x = 10.3f, y = 20.7f, w = 200f, h = 300f, flags = FLAG_SCROLLS, children = intArrayOf(3),
    )
    private val view = addNode(scene, 3, parentId = 2, kind = KIND_NATIVE_VIEW, x = 5.2f, y = 7.4f, w = 100.3f, h = 40.2f)
    private val cover = addNode(scene, 4, parentId = 1, w = W, h = 1f)

    init {
        root.addView(canvasView)
        scene.roots = intArrayOf(1)
        scene.nativeViewIds = hashSetOf(3)
        scene.nativeViewLayoutSeq++
        scene.nativeViewTopologySeq++
        val module = ExactModuleContext(
            androidContext = context, postDelayedHook = { _, _ -> }, removeCallbacksHook = {},
            scheduleFrameHook = {}, cancelFrameHook = {}, postMainHook = { it() },
        )
        host = ExactNativeViewHost(
            context = context, packageName = "dev.exact.test", rootLayout = root, scene = scene,
            canvasView = canvasView, onNativeEvent = { _, _, _, _, _ -> },
            moduleFactory = {
                object : ExactModule(it) {
                    override val views = mapOf(
                        "tile" to ExactNativeFactory { _, _, events ->
                            object : ExactNativeInstance(events) {
                                override val view = View(NativeHoleTest.context)
                                override fun setProps(props: Map<String, String>) {}
                            }
                        },
                    )
                }
            },
            moduleContext = module,
        )
        host.applyTail(
            ByteBuffer.allocate(64).order(ByteOrder.LITTLE_ENDIAN).apply {
                putInt(NATIVE_VIEW_TAIL_MAGIC).put(1.toByte()).putInt(0).putInt(1)
                putInt(3).putInt(4).put("tile".toByteArray()).putInt(2).put("{}".toByteArray())
                flip()
            },
            deltaWhole = true,
        )
    }

    private val viewport get() = (0 until root.childCount).map(root::getChildAt).filterIsInstance<NativeViewport>().single()

    private fun sync() {
        scene.nativeViewLayoutSeq++
        host.sync(failClosed = true)
    }

    /** Where the canvas starts to draw the view, in pixels. It scrolls by whole pixels. */
    private fun origin() = Pair(
        (scroller.x + view.x) * DENSITY - (scroller.scrollX * DENSITY).roundToInt(),
        (scroller.y + view.y) * DENSITY - (scroller.scrollY * DENSITY).roundToInt(),
    )

    /** The window edges of the hole that the canvas cuts now, and what it did for it. */
    private fun hole(): Pair<List<Float>, List<Canvas.DrawOp>> {
        val canvas = Canvas()
        val w = view.width * DENSITY
        val h = view.height * DENSITY
        check(canvasView.nativeViewPunchClipOut!!(canvas, 3, DENSITY, w, h) != ExactCanvasView.PUNCH_SKIP_HIDDEN)
        val (x, y) = origin()
        val move = canvas.ops.singleOrNull { it.op == "translate" }
        val size = canvas.ops.singleOrNull { it.op == "scale" }
        val left = x + (move?.l ?: 0f)
        val top = y + (move?.t ?: 0f)
        return listOf(left, top, left + w * (size?.l ?: 1f), top + h * (size?.t ?: 1f)) to canvas.ops
    }

    private fun holeFits(place: String): List<Int> {
        sync()
        val (left, top) = with(viewport.layoutParams as FrameLayout.LayoutParams) { leftMargin to topMargin }
        val placed = with(viewport.container.layoutParams) { listOf(left, top, left + width, top + height) }
        val cut = hole().first
        check(placed.indices.all { abs(placed[it] - cut[it]) < 0.01f }) { "$place: the view is at $placed, its hole at $cut" }
        return placed
    }

    fun runAll() {
        val rest = holeFits("a list at rest")
        val size = rest[2] - rest[0] to rest[3] - rest[1]
        check(size == (263 to 106)) { "the view keeps its rounded size: $size" }
        for (step in 1..40) {
            // The view stays inside the list, and the offsets fall between two pixels.
            scroller.scrollX = step * 0.11f
            scroller.scrollY = step * 0.17f
            val moved = holeFits("a list scrolled by ${scroller.scrollX}, ${scroller.scrollY}")
            check(moved[2] - moved[0] to moved[3] - moved[1] == size) { "a scroll does not resize the view: $moved" }
        }

        // The list now cuts the view at its lower edge, which the canvas rounds in the window.
        scroller.scrollX = 0f
        scroller.scrollY = 0f
        for (step in 0..20) {
            scroller.height = 30f + step * 0.13f
            sync()
            val edge = ((scroller.y + scroller.height) * DENSITY).roundToInt()
            val shown = with(viewport.layoutParams as FrameLayout.LayoutParams) { topMargin + height }
            check(shown == edge) { "the view ends at $shown, the list at $edge" }
        }
        scroller.height = 300f

        // A box over the list keeps its own part of the canvas, relative to the scrolled view.
        page.opacity = 0.5f
        cover.bgColor = 0xFF112233.toInt()
        cover.y = 0f
        cover.height = 40f
        scroller.scrollY = 1.1f
        sync()
        val out = hole().second.single { it.op == "clipOutRect" }
        check(abs(origin().second + out.b - 40f * DENSITY) < 0.01f) { "the box ends at ${40f * DENSITY}, its part at ${out.b}" }
        page.opacity = 1f
        cover.height = 1f
        scroller.scrollY = 0f

        // The canvas draws a turned view and its hole around the same centre.
        canvasView.samples = mapOf(3 to GestureController.TransformState().apply { rotateDeg = 15f })
        sync()
        check(hole().second.isEmpty()) { "a turned view" }
        canvasView.samples = emptyMap()
        host.onDestroy()
    }
}
