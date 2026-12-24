package exact.android

import android.content.Context
import android.graphics.Canvas
import android.graphics.Outline
import android.graphics.Paint
import android.graphics.RenderNode
import android.os.Build
import android.view.ViewGroup
import android.widget.FrameLayout
import exact.android.NativeViewHostTest.addNode
import java.nio.ByteBuffer
import java.nio.ByteOrder
import sun.misc.Unsafe

/** A native view keeps showing while its scroller stretches past the end of its content. */
internal object NativeStretchTest {
    private const val VIEW = 0xFF123456.toInt()
    private const val W = 300f
    private const val H = 200f

    private class HardwareCanvas : Canvas() {
        val layers = ArrayList<Canvas>()
        override fun isHardwareAccelerated() = true
        override fun drawRenderNode(node: RenderNode) {
            layers.add(node.recorded)
        }
    }

    private class Tile(context: Context) : ViewGroup(context) {
        override fun onDraw(canvas: Canvas) =
            canvas.drawRect(0f, 0f, 100f, 40f, Paint().apply { color = VIEW })
    }

    private class Tiles(context: ExactModuleContext, app: Context) : ExactModule(context) {
        private fun tile(app: Context, events: ExactNativeEvents) = object : ExactNativeInstance(events) {
            override val view = Tile(app)
            override fun setProps(props: Map<String, String>) {}
        }

        override val views = mapOf(
            "tile" to ExactNativeFactory.of<Tiles> { _, _, events -> tile(app, events) },
            "surface-tile" to ExactNativeFactory.of<Tiles>(separateSurface = true) { _, _, events -> tile(app, events) },
        )
    }

    /** A scroller 2 that holds one [tag] with rounded corners at half opacity. */
    private class Page(tag: String) {
        val context = Context().apply { resources.displayMetrics.density = 1f }
        private val root = FrameLayout(context)
        val canvasView = ExactCanvasView(context).apply { setSizeForTest(W.toInt(), H.toInt()) }
        private val scene = SceneState()

        init {
            root.addView(canvasView)
            addNode(scene, 1, w = W, h = H, children = intArrayOf(2))
            addNode(scene, 2, parentId = 1, w = W, h = H, children = intArrayOf(3))
            addNode(scene, 3, parentId = 2, kind = KIND_NATIVE_VIEW, w = 100f, h = 40f, opacity = 0.5f).apply {
                radiusTL = 8f
                radiusTR = 8f
                radiusBL = 8f
                radiusBR = 8f
            }
            scene.roots = intArrayOf(1)
            scene.nativeViewIds = hashSetOf(3)
            scene.nativeViewLayoutSeq++
            scene.nativeViewTopologySeq++
            val host = ExactNativeViewHost(
                context = context, packageName = "dev.exact.test", rootLayout = root, scene = scene,
                canvasView = canvasView, onNativeEvent = { _, _, _, _, _ -> },
                moduleFactory = { Tiles(it, context) },
                moduleContext = ExactModuleContext(
                    androidContext = context, postDelayedHook = { _, _ -> }, removeCallbacksHook = {},
                    scheduleFrameHook = {}, cancelFrameHook = {}, postMainHook = { it() },
                ),
            )
            host.applyTail(mount(3, tag), deltaWhole = true)
            host.sync(failClosed = true)
        }

        private fun mount(id: Int, tag: String): ByteBuffer = ByteBuffer.allocate(64).order(ByteOrder.LITTLE_ENDIAN).apply {
            putInt(NATIVE_VIEW_TAIL_MAGIC).put(1.toByte()).putInt(0).putInt(1).putInt(id)
            putInt(tag.length).put(tag.toByteArray()).putInt(2).put("{}".toByteArray())
            flip()
        }

        /** Whether the view draws behind the canvas, where a hole shows it. */
        fun showsBehind(): Boolean {
            val viewport = (0 until root.childCount).map(root::getChildAt).filterIsInstance<NativeViewport>().single()
            if (!viewport.clipToOutline) return true
            val outline = Outline().also { viewport.outlineProvider.getOutline(viewport, it) }
            return outline.right > 0 && outline.bottom > 0
        }

        /** Draw the scroller as the canvas does. Whether the view asked for a hole, and in which canvas. */
        fun draw(canvas: Canvas): Pair<Boolean, Canvas> {
            lateinit var drawn: Pair<Boolean, Canvas>
            canvasView.edges.draw(canvas, 2, W, H) { target ->
                val hole = canvasView.nativeViewPunchClipOut!!(target, 3, 1f, 100f, 40f)
                drawn = (hole != ExactCanvasView.PUNCH_SKIP_HIDDEN) to target
            }
            return drawn
        }
    }

    private fun Canvas.drawsView() = ops.any { it.op == "drawRect" && it.color == VIEW }

    fun runAll() = atLevel(31) {
        val page = Page("tile")
        val rest = HardwareCanvas()
        check(page.draw(rest) == (true to rest) && page.showsBehind()) { "a view at rest shows through a hole" }

        page.context.edgeStretched = true
        val screen = HardwareCanvas()
        val (hole, layer) = page.draw(screen)
        check(!hole && screen.layers == listOf(layer)) { "a hole in the stretched content would show the page" }
        val alpha = layer.ops.indexOfFirst { it.op == "saveLayerAlpha" && it.alpha == 128 && it.r == 100f && it.b == 40f }
        val clip = layer.ops.indexOfFirst { it.op == "clipPath" && it.r == 100f && it.b == 40f }
        val view = layer.ops.indexOfFirst { it.op == "drawRect" && it.color == VIEW }
        check(alpha in 0 until clip && clip < view) { "the stretched content draws the view as it is shown: ${layer.ops}" }
        check(!page.showsBehind()) { "a view drawn in the stretched content does not show behind the canvas too" }

        page.context.edgeStretched = false
        check(page.draw(rest).first && page.showsBehind()) { "the view shows through its hole again after the stretch" }

        // No recording can hold a view with a surface of its own, so its scroller stays still.
        val surface = Page("surface-tile").apply { context.edgeStretched = true }
        val still = HardwareCanvas()
        check(surface.draw(still) == (true to still) && still.layers.isEmpty() && !still.drawsView()) {
            "a surface shows through a hole in content that does not stretch"
        }
        check(surface.showsBehind()) { "a surface stays behind the canvas" }
    }

    /** The JVM's android.jar reports a level that has no stretch. */
    private fun atLevel(level: Int, body: () -> Unit) {
        val unsafe = Unsafe::class.java.getDeclaredField("theUnsafe").apply { isAccessible = true }.get(null) as Unsafe
        val sdk = Build.VERSION::class.java.getField("SDK_INT")
        // Reading it runs the class initializer, which would overwrite the level.
        val jvm = sdk.getInt(null)
        @Suppress("DEPRECATION")
        fun report(level: Int) = unsafe.putInt(unsafe.staticFieldBase(sdk), unsafe.staticFieldOffset(sdk), level)
        report(level)
        try {
            body()
        } finally {
            report(jvm)
        }
    }
}
