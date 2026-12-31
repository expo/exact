package exact.android

import android.app.Activity
import android.util.Log
import android.view.KeyEvent
import android.view.MotionEvent
import android.widget.FrameLayout
import dev.exact.shell.ExactWorldSurface
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.roundToInt

private object WorldMotionNative {
    @JvmStatic external fun shown(session: Long): ByteArray?
    @JvmStatic external fun pending(session: Long): Boolean
    @JvmStatic external fun answer(session: Long, ready: Boolean, available: Boolean)
}

/**
 * Opt-in world host compiled only when an app declares embedded worlds
 * (LLP 1221.000 D4.3, LLP 1225.004 D1/D4). Mounts ExactWorldSurface
 * (libexact_surface.so) behind ExactCanvasView (libexact_android.so).
 */
internal class ExactWorldHost {
    companion object {
        const val POST_ACCEPTED: Int = ExactWorldSurface.POST_ACCEPTED
        const val POST_FULL: Int = ExactWorldSurface.POST_FULL
        const val POST_OVERSIZED: Int = ExactWorldSurface.POST_OVERSIZED
        const val POST_CLOSED: Int = ExactWorldSurface.POST_CLOSED

        internal const val STATE_UNATTACHED = 0
        internal const val STATE_ATTACHED = 1
        internal const val STATE_CLOSED = 2

        /**
         * Map lifecycle state + optional surface post result into the wire outcome:
         * - While unattached (before `attach()` finishes), return `POST_FULL` so callers
         *   queue initial messages in `pendingWorldPosts` until `attach()` / `onReady()` wakes them.
         * - Once permanently closed (no world asset, attach failure, or `onDestroy()`), return
         *   `POST_CLOSED`.
         */
        internal fun resolvePostStatus(
            target: String,
            state: Int,
            surfacePost: (() -> Int)?,
        ): Int {
            if (target != "world") return POST_ACCEPTED
            return when (state) {
                STATE_ATTACHED -> surfacePost?.invoke() ?: POST_CLOSED
                STATE_UNATTACHED -> POST_FULL
                else -> POST_CLOSED
            }
        }
    }

    private data class Canvas(val node: Int, val generation: Int, val name: String)
    private class Mount(val canvas: Canvas, val game: ExactWorldSurface, val view: android.view.SurfaceView) {
        val placement = FieldPlacement()
        fun place(page: ExactCanvasView) {
            val node = page.scene.nodes[canvas.node]
            val d = page.density
            if (node == null || node.generation != canvas.generation ||
                !placement.resolve(page.scene, node, 0, d, page::gestureTransform) || placement.alpha <= 0f) {
                view.visibility = android.view.View.INVISIBLE
                return
            }
            val w = (node.shownWidth * placement.scale * d).roundToInt()
            val h = (node.shownHeight * placement.scaleY * d).roundToInt()
            val params = view.layoutParams
            if (params.width != w || params.height != h) {
                params.width = w.coerceAtLeast(0)
                params.height = h.coerceAtLeast(0)
                view.layoutParams = params
            }
            view.x = page.x + placement.x * d
            view.y = page.y + placement.y * d
            view.visibility = if (w > 0 && h > 0) android.view.View.VISIBLE else android.view.View.INVISIBLE
        }
    }

    @Volatile private var state = STATE_UNATTACHED
    @Volatile private var surface: ExactWorldSurface? = null
    @Volatile private var latestJson: String? = null
    @Volatile private var wanted = emptyList<Canvas>()
    @Volatile private var mounted = emptyList<Mount>()
    @Volatile private var root: FrameLayout? = null
    private lateinit var page: ExactCanvasView
    private lateinit var game: String
    private lateinit var record: (String, String) -> Unit
    private lateinit var wake: () -> Unit
    private var started = false
    private var resumed = false
    private var focused = false
    private var active: Mount? = null

    // The owner stops taking posts at the first full inbox. Its retry belongs to that generation.
    private var waiting: Canvas? = null

    fun attach(
        activity: Activity,
        rootLayout: FrameLayout,
        canvasView: ExactCanvasView,
        onRecord: (String, String) -> Unit,
        onWake: () -> Unit = {},
    ) {
        if (state == STATE_CLOSED) return
        game = activity.assets.open("world.name").bufferedReader().use { it.readText().trim() }
        page = canvasView
        page.passThroughUnclaimedTouches = true
        record = onRecord
        wake = onWake
        root = rootLayout
        rootLayout.viewTreeObserver.addOnPreDrawListener {
            for (mount in mounted) mount.place(page)
            true
        }
        reconcile()
    }

    /** On the owner thread, before posts from the same turn. */
    fun turned(session: Long) {
        WorldMotionNative.shown(session)?.let(::show)
    }

    internal fun show(bytes: ByteArray) {
        val rows = ByteBuffer.wrap(bytes).order(ByteOrder.LITTLE_ENDIAN)
        wanted = buildList {
            while (rows.hasRemaining()) {
                val node = rows.int
                val generation = rows.int
                val name = String(ByteArray(rows.int).also(rows::get), Charsets.UTF_8)
                add(Canvas(node, generation, name))
                val args = rows.int
                rows.position(rows.position() + args + 4)
            }
        }
        root?.post { reconcile() }
    }

    private fun reconcile() {
        val parent = root ?: return
        val shown = wanted
        for (old in mounted) if (old.canvas !in shown) remove(old)
        for (row in shown) {
            if (mounted.any { it.canvas == row }) continue
            val host = ExactWorldSurface(parent.context as Activity, game, row.name, object : ExactWorldSurface.Listener {
                override fun onTouch(event: MotionEvent) {
                    if (event.actionMasked == MotionEvent.ACTION_DOWN) active = mounted.find { it.canvas == row }
                }

                override fun onReady() {
                    Log.i("ExactWorldHost", "world ready: ${row.name}")
                    wake()
                }

                override fun onFailure(message: String) {
                    Log.e("ExactWorldHost", "world failure (${row.name}): $message")
                    wake()
                }

                override fun onRecord(json: String) {
                    if (row !in wanted) return
                    if (row.name == "world") latestJson = json
                    record(row.name, json)
                }
            })
            val view = host.attachTo(parent)
            // The first window insets may have arrived before this canvas joined the page.
            view.requestApplyInsets()
            if (EXACT_NATIVE_VIEWS_ENABLED) view.z = -1_000_000f
            val mount = Mount(row, host, view)
            mount.place(page)
            mounted = mounted + mount
            if (row.name == "world") surface = host
            if (started) host.onStart()
            if (resumed) host.onResume()
            host.onWindowFocusChanged(focused)
        }
        state = STATE_ATTACHED
        wake()
    }

    private fun remove(old: Mount) {
        mounted = mounted - old
        if (active === old) active = null
        if (old.game === surface) {
            surface = null
            latestJson = null
        }
        old.game.onDestroy()
        root?.removeView(old.view)
    }

    fun answerMotion(session: Long): Boolean {
        if (!WorldMotionNative.pending(session)) return false
        val available = surface?.accelerometerAvailable()
        WorldMotionNative.answer(session, available != null, available == true)
        return WorldMotionNative.pending(session)
    }

    fun latestRecord(): String? = latestJson

    fun postMessage(target: String, text: String): Int {
        val row = wanted.firstOrNull { it.name == target }
        val retry = waiting
        waiting = null
        if (retry != null && retry != row) return POST_CLOSED
        if (row == null) return resolvePostStatus(target, state, null)
        val current = mounted.find { it.canvas == row }
        val result = current?.game?.postMessage(text) ?: POST_FULL
        if (result == POST_FULL) waiting = row
        return result
    }

    fun onStart() {
        started = true
        for (mount in mounted) mount.game.onStart()
    }

    fun onStop() {
        started = false
        for (mount in mounted) mount.game.onStop()
    }

    fun onPause() {
        resumed = false
        for (mount in mounted) mount.game.onPause()
    }

    fun onResume() {
        resumed = true
        for (mount in mounted) mount.game.onResume()
    }

    fun onDestroy() {
        state = STATE_CLOSED
        wanted = emptyList()
        for (mount in mounted) remove(mount)
        root = null
    }

    fun onWindowFocusChanged(hasFocus: Boolean) {
        focused = hasFocus
        for (mount in mounted) mount.game.onWindowFocusChanged(hasFocus)
    }

    fun onTrimMemory(level: Int) {
        for (mount in mounted) mount.game.onTrimMemory(level)
    }

    fun dispatchKeyEvent(event: KeyEvent): Boolean =
        (active?.game ?: surface ?: mounted.firstOrNull()?.game)?.dispatchKeyEvent(event) ?: false

    fun dispatchGenericMotionEvent(event: MotionEvent): Boolean =
        (active?.game ?: surface ?: mounted.firstOrNull()?.game)?.dispatchGenericMotionEvent(event) ?: false
}

internal const val APP_SURFACES = false
internal const val SURFACE_KEYBOARD = false
internal fun SurfaceCanvas.blurSurface(id: Int) {}
internal typealias CanvasOwner = MotionOwner
internal fun SceneState.isSurface(node: SceneNode) = false
typealias SurfaceCanvas = KeyCanvas
internal fun SurfaceCanvas.cancelSurfaces() {}
internal fun SurfaceCanvas.recheckSurfaces() {}
internal fun SurfaceCanvas.hasSurface(node: SceneNode) = false
internal fun SurfaceCanvas.hasCanvas() = false
internal fun SurfaceCanvas.describeSurface(node: SceneNode, info: android.view.accessibility.AccessibilityNodeInfo) {}
internal fun SurfaceCanvas.hasSurfaceDescendant(id: Int) = false
internal fun SurfaceCanvas.drawSurface(node: SceneNode, canvas: android.graphics.Canvas, width: Float, height: Float, corners: android.graphics.Path?) {}
