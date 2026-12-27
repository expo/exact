package exact.android

import android.app.Activity
import android.graphics.Canvas
import android.graphics.Rect
import android.os.SystemClock
import android.util.Log
import android.view.InputDevice
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.TextureView
import android.view.View
import android.view.ViewConfiguration
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityManager
import android.view.accessibility.AccessibilityNodeInfo
import android.widget.FrameLayout
import dev.exact.shell.ExactAppSurface
import dev.exact.shell.ExactWorldSurface
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.abs
import kotlin.math.hypot
import kotlin.math.roundToInt

/** A mounted canvas that names a surface. */
internal class ShownSurface(val node: Int, val generation: Int, val name: String, val args: ByteArray, val pans: Int = 0) {
    fun isSame(other: ShownSurface): Boolean = node == other.node && generation == other.generation

    companion object {
        fun read(rows: ByteArray): List<ShownSurface> {
            val buffer = ByteBuffer.wrap(rows).order(ByteOrder.LITTLE_ENDIAN)
            fun field() = ByteArray(buffer.int).also(buffer::get)
            val shown = ArrayList<ShownSurface>()
            while (buffer.hasRemaining()) {
                shown.add(ShownSurface(buffer.int, buffer.int, String(field(), Charsets.UTF_8), field(), buffer.int))
            }
            return shown
        }
    }
}

internal const val APP_SURFACES = true

open class CanvasOwner : MotionOwner() {
    internal var shownSurface: ShownSurface? = null
    internal fun isSurface(node: SceneNode) = shownSurface?.let {
        it.node == node.id && it.generation == node.generation
    } == true
}

abstract class SurfaceCanvas(context: android.content.Context) : KeyCanvas(context) {
    internal var surface: CanvasSurface? = null
        set(value) {
            field?.dirty()
            field = value
            value?.dirty()
            invalidate()
        }

    override fun onFocusChanged(gained: Boolean, direction: Int, from: Rect?) {
        super.onFocusChanged(gained, direction, from)
        if (!gained) surface?.input?.releaseKeys()
    }

    internal fun cancelSurface() = surface?.input?.cancel()

    internal fun recheckSurface() = surface?.input?.recheck()

    override fun dispatchGenericMotionEvent(event: MotionEvent): Boolean =
        surface?.input?.wheel(event) == true || super.dispatchGenericMotionEvent(event)

    override fun draw(canvas: Canvas) {
        surface?.beginFrame()
        super.draw(canvas)
        val current = surface ?: return
        // A culled node still owns its swapchain. Consume pending buffers so Vulkan can present again.
        if (!current.painted && current.texture.width > 0 && canvas.isHardwareAccelerated) {
            val save = canvas.save()
            canvas.clipRect(0f, 0f, 0f, 0f)
            current.texture.draw(canvas)
            canvas.restoreToCount(save)
        }
    }

    internal fun hasSurface(node: SceneNode) = surface?.matches(node) == true

    internal fun describeSurface(node: SceneNode, info: AccessibilityNodeInfo) {
        val value = surface?.takeIf { it.matches(node) }?.description ?: return
        info.liveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
        if (value.isEmpty()) return
        info.text = value
        // TalkBack reads a description in place of the text.
        info.contentDescription?.let { info.contentDescription = "$it, $value" }
    }

    internal fun hasSurfaceDescendant(id: Int) = surface?.ancestors?.contains(id) == true

    internal fun drawSurface(canvas: Canvas, width: Float, height: Float, corners: android.graphics.Path?) {
        canvas.drawPageTexture(corners) { surface?.draw(canvas, width, height) }
    }
}

/** Keep the producer attached even while its node is outside the page. */
internal class CanvasSurface(
    private val row: ShownSurface,
    texture: TextureView,
    private val page: ExactCanvasView,
    private val listener: ExactWorldSurface.Listener,
) : TextureHolder(texture, page) {
    lateinit var input: SurfaceInput
    val ancestors = HashSet<Int>()
    var painted = false

    fun beginFrame() {
        painted = false
        ancestors.clear()
        page.scene.markAncestors(row.node, ancestors)
    }

    var ready = false
        set(value) {
            field = value
            dirty()
            page.invalidate()
        }

    // A cached row would otherwise replay the previous frame without updating the texture.
    fun dirty() = page.scene.markEnclosingRowDirty(row.node)

    override fun onDescendantInvalidated(child: View, target: View) {
        dirty()
        super.onDescendantInvalidated(child, target)
    }

    var description = ""
        private set

    fun describe(text: String) {
        if (description == text) return
        description = text
        val ax = page.ax
        if (ax.isSurfaceExposed() && row.node in ax.exposedVirtualIds() &&
            page.scene.nodes[row.node]?.let(::matches) == true
        ) {
            ax.sendVirtual(row.node, AccessibilityEvent.TYPE_WINDOW_CONTENT_CHANGED) {
                it.contentChangeTypes = AccessibilityEvent.CONTENT_CHANGE_TYPE_TEXT
            }
        }
    }

    fun matches(node: SceneNode) = node.id == row.node && node.generation == row.generation

    // The page supplies the animated size when it paints this node.
    override fun onLayout(changed: Boolean, l: Int, t: Int, r: Int, b: Int) {}

    fun draw(canvas: Canvas, width: Float, height: Float) {
        if (!canvas.isHardwareAccelerated || width <= 0f || height <= 0f) return
        val w = width.roundToInt().coerceAtLeast(1)
        val h = height.roundToInt().coerceAtLeast(1)
        val limit = minOf(8192, canvas.maximumBitmapWidth, canvas.maximumBitmapHeight)
        if (w > limit || h > limit) {
            listener.onFailure("Surface is ${w}x$h pixels. Reduce each canvas dimension to $limit pixels or less.")
            return
        }
        if (texture.width != w || texture.height != h) texture.layout(0, 0, w, h)
        // The first draw creates the SurfaceTexture. Hide it until Vulkan presents.
        if (!ready) canvas.clipRect(0f, 0f, 0f, 0f)
        canvas.scale(width / w, height / h)
        painted = true
        texture.draw(canvas)
    }
}

/**
 * The host of an app whose own Rust types draw its canvases (LLP 1009), in place of the one that
 * holds a game. It shows one surface at a time, in its canvas.
 */
internal class ExactWorldHost {
    private class Mounted(val row: ShownSurface) {
        lateinit var surface: ExactAppSurface
        lateinit var view: CanvasSurface
        var ending = false
        val reader = AccessibilityManager.AccessibilityStateChangeListener { surface.setReading(it) }

        /** Read and written on the owner thread. */
        val report = SurfaceReport(row)
    }

    /** Set on the main thread and read on both. */
    @Volatile private lateinit var activity: ExactActivity
    private lateinit var root: FrameLayout
    private lateinit var page: ExactCanvasView
    private lateinit var record: (String, String) -> Unit
    private var rows: List<ShownSurface> = emptyList()
    @Volatile private var mounted: Mounted? = null
    // A failed generation keeps its place and any undelivered error, without a view or renderer.
    @Volatile private var ended: SurfaceReport? = null
    private var started = false
    private var resumed = false
    private var focused = false
    private var destroyed = false
    private val refuse = Runnable { refuseOthers() }

    /** The canvases that another surface keeps out. Read and written on the owner thread. */
    private var waiting: List<SurfaceReport> = emptyList()

    fun attach(
        activity: Activity,
        rootLayout: FrameLayout,
        canvasView: ExactCanvasView,
        onRecord: (String, String) -> Unit,
        @Suppress("UNUSED_PARAMETER") onWake: () -> Unit = {},
    ) {
        root = rootLayout
        record = onRecord
        page = canvasView
        this.activity = activity as ExactActivity
        // The owner thread starts the page before the activity has its views.
        activity.owner.execute { activity.sessionHandle.takeIf { it != 0L }?.let(::turned) }
    }

    fun latestRecord(): String? = null

    /** What the page shows and sends, after each turn on the owner thread. */
    fun turned(session: Long) {
        if (!::activity.isInitialized) return
        SurfaceNative.takeShown(session)?.let { bytes ->
            val shown = ShownSurface.read(bytes)
            activity.postOwnerResult { show(shown) }
        }
        while (true) {
            val message = Native.takeSurfaceMessage(session) ?: break
            if (message.size != 2) {
                Log.e("Exact", "Expected a surface name and message from the session.")
                continue
            }
            val (name, text) = message
            activity.postOwnerResult { post(name, text) }
        }
        // The scene that this turn gave can have the canvas of a text that waits.
        if (waiting.any { it.waits }) activity.owner.execute { waiting.forEach(::hear) }
        val report = mounted?.report ?: ended ?: return
        if (report.waits) activity.owner.execute { hear(report) }
    }

    private fun show(shown: List<ShownSurface>) {
        if (destroyed) return
        val changed = rows.size != shown.size || rows.indices.any { !rows[it].isSame(shown[it]) }
        rows = shown
        val current = mounted
        val row = current?.let { shown.find(it.row::isSame) }
        if (current != null && row != null) {
            current.surface.setArgs(row.args)
        } else if (ended?.let { shown.any(it.row::isSame) } != true) {
            ended = null
            unmount()
            shown.firstOrNull()?.let(::mount)
        }
        // A page that leaves keeps its canvas until the next page covers it.
        if (!changed) return
        root.removeCallbacks(refuse)
        if (shown.size > 1) {
            val first = mounted?.row ?: ended?.row
            activity.owner.execute {
                waiting = waiting.filter { report ->
                    shown.any(report.row::isSame) && first?.isSame(report.row) != true
                }
            }
            root.postDelayed(refuse, REFUSE_AFTER_MS)
        } else {
            activity.owner.execute { waiting = emptyList() }
        }
    }

    private fun mount(row: ShownSurface) {
        val next = Mounted(row)
        val hear = Runnable {
            activity.owner.execute {
                if (mounted !== next) return@execute
                next.surface.takeDescription()?.let { text ->
                    activity.postOwnerResult {
                        if (mounted === next) next.view.describe(text)
                    }
                }
                hear(next.report)
            }
        }
        val listener = object : ExactWorldSurface.Listener {
            // The surface has shown its first picture.
            override fun onReady() {
                if (mounted === next) next.view.ready = true
            }

            override fun onFailure(message: String) {
                if (mounted !== next || next.ending) return
                next.ending = true
                activity.owner.execute {
                    // Preserve unread messages before destroying their native queue.
                    val report = next.report
                    val pending = generateSequence(report.take).toCollection(ArrayDeque())
                    report.take = { pending.removeFirstOrNull() }
                    report.failure = message
                    // Size refusals come from draw. Detach on a later main-thread turn.
                    activity.postOwnerResult {
                        if (mounted !== next) return@postOwnerResult
                        ended = report
                        unmount()
                    }
                    hear(report)
                }
            }

            override fun onRecord(json: String) {
                if (mounted === next) record(row.name, json)
            }
        }
        next.report.take = { next.surface.takeMessage() }
        next.surface = ExactAppSurface(activity, row.name, listener, hear)
        next.surface.setArgs(row.args)
        val texture = TextureView(activity)
        texture.surfaceTextureListener = next.surface
        next.view = CanvasSurface(row, texture, page, listener)
        mounted = next
        root.addView(next.view, 0, FrameLayout.LayoutParams(0, 0))
        page.surface = next.view
        page.scene.shownSurface = row
        next.view.input = SurfaceInput(page, row, next.surface)
        page.setOnTouchListener(next.view.input)
        page.context.getSystemService(AccessibilityManager::class.java)?.let { manager ->
            manager.addAccessibilityStateChangeListener(next.reader)
            next.surface.setReading(manager.isEnabled)
        }
        hear.run()
        if (started) next.surface.onStart()
        if (resumed) next.surface.onResume()
        next.surface.onWindowFocusChanged(focused)
    }

    private fun unmount() {
        val last = mounted ?: return
        mounted = null
        page.setOnTouchListener(null)
        page.scene.shownSurface = null
        last.view.input.cancel()
        page.context.getSystemService(AccessibilityManager::class.java)
            ?.removeAccessibilityStateChangeListener(last.reader)
        page.surface = null
        last.surface.onDestroy()
        root.removeView(last.view)
    }

    private fun refuseOthers() {
        val current = mounted?.row ?: ended?.row ?: return
        val others = rows.filterNot(current::isSame)
        activity.owner.execute {
            waiting = others.map { row ->
                waiting.find { it.row.isSame(row) } ?: SurfaceReport(row).apply {
                    failure = "One app surface can be mounted at a time. Remove \"${current.name}\" before showing \"${row.name}\"."
                    Log.e("Exact", "surface ${row.name}: $failure")
                }
            }
            waiting.forEach(::hear)
        }
    }

    /** Gives the page each text of `report` in turn, on the owner thread. */
    private fun hear(report: SurfaceReport) {
        val session = activity.sessionHandle
        if (session == 0L) return
        val gave = report.give { failed, text ->
            val row = report.row
            SurfaceNative.report(session, row.node, row.generation, failed, text, activity.nowMs())
        }
        if (gave) activity.drainOwner()
    }

    private fun post(name: String, text: String) {
        val current = mounted?.takeIf { it.row.name == name }
        val why = when (current?.surface?.postMessage(text)) {
            ExactWorldSurface.POST_ACCEPTED -> return
            ExactWorldSurface.POST_FULL -> "its earlier messages wait"
            ExactWorldSurface.POST_OVERSIZED -> "it is too long"
            else -> "the surface is not mounted"
        }
        Log.w("Exact", "a message for surface $name was dropped: $why")
    }

    fun onStart() {
        started = true
        mounted?.surface?.onStart()
    }

    fun onStop() {
        started = false
        mounted?.surface?.onStop()
    }

    fun onPause() {
        mounted?.view?.input?.cancel()
        resumed = false
        mounted?.surface?.onPause()
    }

    fun onResume() {
        resumed = true
        mounted?.surface?.onResume()
    }

    fun onDestroy() {
        destroyed = true
        if (::root.isInitialized) root.removeCallbacks(refuse)
        unmount()
    }

    fun onWindowFocusChanged(hasFocus: Boolean) {
        if (!hasFocus) mounted?.view?.input?.run {
            cancel()
            releaseKeys()
        }
        focused = hasFocus
        mounted?.surface?.onWindowFocusChanged(hasFocus)
    }

    fun onTrimMemory(level: Int) {
        mounted?.surface?.onTrimMemory(level)
    }

    fun dispatchKeyEvent(event: KeyEvent) = mounted?.view?.input?.key(event) == true

    fun dispatchGenericMotionEvent(@Suppress("UNUSED_PARAMETER") event: MotionEvent): Boolean = false

    companion object {
        private const val REFUSE_AFTER_MS = 1_000L
    }
}

/** The texts of one canvas that the page has yet to hear: its messages, then why it failed. */
internal class SurfaceReport(val row: ShownSurface) {
    var take: () -> String? = { null }
    var failure: String? = null
    private var held: String? = null
    private var failed = false

    /** Whether the page did not have the canvas for a text. */
    var waits = false
        private set

    /** Calls `page` with each text until it takes one no more. Answers whether it took any. */
    fun give(page: (failed: Boolean, text: String) -> Boolean): Boolean {
        var gave = false
        while (true) {
            val text = held ?: take()
            val why = if (text == null && !failed) failure else null
            val next = text ?: why
            if (next == null) {
                waits = false
                return gave
            }
            if (!page(why != null, next)) {
                held = text
                waits = true
                return gave
            }
            held = null
            failed = failed || why != null
            gave = true
        }
    }
}

/** The activity asks this queue after each turn. A game's one keeps the page's messages here. */
internal class ExactWorldPostQueue {
    fun isNotEmpty(): Boolean = false

    fun clearRetryScheduled() {}

    fun drainOnOwner(
        sessionHandle: Long,
        worldHost: ExactWorldHost,
        @Suppress("UNUSED_PARAMETER") scheduleRetry: () -> Unit,
    ) = worldHost.turned(sessionHandle)
}

/** The contacts of one mount. Android reorders the indices in a MotionEvent after each lift. */
internal class SurfaceInput(
    private val page: ExactCanvasView,
    private val row: ShownSurface,
    private val surface: ExactAppSurface,
) : View.OnTouchListener {
    private class Finger(val id: Int, var x: Float, var y: Float)

    private val fingers = arrayOfNulls<Finger>(16)
    private val path = longArrayOf(row.node.toLong())
    /** The keys whose press the surface heard. */
    private val held = ArrayList<KeyEvent>()
    private var captured = false
    private var watching = false
    private var focused = false
    private var span = 0f
    private var pinching = false
    private var ended = false

    private fun live() = isCanvasTargetLive(page.scene, row.node, row.generation)

    private fun hits(event: MotionEvent) = page.hitTest(event.x / page.density, event.y / page.density)

    private fun local(x: Float, y: Float): FloatArray? {
        val point = page.scene.tapPositions(path, 0, x / page.density, y / page.density, page::restingTransform)
        if (point.isEmpty()) return null
        return floatArrayOf(Double.fromBits(point[1]).toFloat(), Double.fromBits(point[2]).toFloat())
    }

    /** A press goes to the surface that has the focus. Its release follows it, once. */
    fun key(event: KeyEvent): Boolean {
        val at = held.indexOfFirst { it.keyCode == event.keyCode && it.deviceId == event.deviceId }
        if (event.action != KeyEvent.ACTION_DOWN) {
            if (at < 0) return false
            held.removeAt(at)
            return surface.dispatchKeyEvent(event)
        }
        if (!focused || !page.isFocused || !live() || !surface.dispatchKeyEvent(event)) return false
        if (at < 0) held.add(event)
        return true
    }

    /** Something else takes the keys now. */
    fun releaseKeys() {
        val now = SystemClock.uptimeMillis()
        for (key in held) {
            surface.dispatchKeyEvent(KeyEvent.changeAction(KeyEvent.changeTimeRepeat(key, now, 0), KeyEvent.ACTION_UP))
        }
        held.clear()
    }

    /** The page changed, and can cover the canvas. */
    fun recheck() {
        if (live()) return
        cancel()
        releaseKeys()
    }

    fun wheel(event: MotionEvent): Boolean {
        if (event.actionMasked != MotionEvent.ACTION_SCROLL || !event.isFromSource(InputDevice.SOURCE_CLASS_POINTER) ||
            !live() || hits(event).topId != row.node) return false
        val at = local(event.x, event.y) ?: return false
        val config = ViewConfiguration.get(page.context)
        val x = event.getAxisValue(MotionEvent.AXIS_HSCROLL) * config.scaledHorizontalScrollFactor
        val y = -event.getAxisValue(MotionEvent.AXIS_VSCROLL) * config.scaledVerticalScrollFactor
        val turn = event.metaState and KeyEvent.META_SHIFT_ON != 0 && y != 0f
        surface.wheel(at[0], at[1], (if (turn) y else x) / page.density, (if (turn) 0f else y) / page.density)
        return true
    }

    override fun onTouch(view: View, event: MotionEvent): Boolean {
        val action = event.actionMasked
        if (action == MotionEvent.ACTION_DOWN) {
            cancel()
            captured = false
            if (ExactPredictiveBack.ENABLED && page.predictiveBackTakes(event)) return false
            val hit = if (live()) hits(event).takeIf { it.topId == row.node } else null
            focused = hit != null && page.requestFocus()
            if (hit == null) {
                releaseKeys()
                return false
            }
            captured = true
            ended = false
            watching = row.pans != 0 && hit.scrollId != 0
            if (watching) page.handleTouch(event, hit.scrolling())
        }
        if (!captured) return false
        if (action == MotionEvent.ACTION_CANCEL || !live()) cancel()
        if (watching && action != MotionEvent.ACTION_DOWN) {
            page.handleTouch(event, null)
            if (page.draggingScroll) {
                // The page hears the rest of the touch.
                watching = false
                captured = false
                cancel()
                return true
            }
        }
        if (!ended) {
            when (action) {
                MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN -> down(event, event.actionIndex)
                MotionEvent.ACTION_MOVE -> {
                    for (i in 0 until event.historySize) move(event, i)
                    move(event, -1)
                }
                MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> up(event, event.actionIndex)
            }
        }
        if (action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_CANCEL) {
            watching = false
            captured = false
            cancel()
        }
        return true
    }

    /** The scroller that watched this touch forgets it. */
    private fun unwatch() {
        if (!watching) return
        watching = false
        val now = SystemClock.uptimeMillis()
        val event = MotionEvent.obtain(now, now, MotionEvent.ACTION_CANCEL, 0f, 0f, 0)
        page.handleTouch(event, null)
        event.recycle()
    }

    private fun down(event: MotionEvent, index: Int) {
        val slot = fingers.indexOfFirst { it == null }
        if (slot < 0 || pinching) return
        val at = local(event.getX(index), event.getY(index)) ?: return
        fingers[slot] = Finger(event.getPointerId(index), at[0], at[1])
        surface.pointer(MotionEvent.ACTION_DOWN, slot, at[0], at[1])
        span = distance()
    }

    private fun distance(): Float {
        val a = fingers[0] ?: return 0f
        val b = fingers[1] ?: return 0f
        return hypot(b.x - a.x, b.y - a.y)
    }

    private fun pinch(action: Int, scale: Float) {
        val a = fingers[0] ?: return
        val b = fingers[1] ?: return
        surface.pinch(action, (a.x + b.x) / 2, (a.y + b.y) / 2, scale)
    }

    private fun move(event: MotionEvent, history: Int) {
        if (ended) return
        for (finger in fingers) {
            if (finger == null) continue
            val i = event.findPointerIndex(finger.id)
            if (i < 0) return cancel()
            val at = if (history < 0) local(event.getX(i), event.getY(i))
                else local(event.getHistoricalX(i, history), event.getHistoricalY(i, history))
            if (at == null) return cancel()
            finger.x = at[0]
            finger.y = at[1]
        }
        val next = distance()
        if (!pinching && span > 0 && abs(next - span) * page.density > page.touchSlop) {
            pointers(MotionEvent.ACTION_CANCEL)
            pinching = true
            unwatch()
            pinch(MotionEvent.ACTION_DOWN, 1f)
        }
        if (pinching) {
            if (next > 0) {
                pinch(MotionEvent.ACTION_MOVE, next / span)
                span = next
            }
        } else pointers(MotionEvent.ACTION_MOVE)
    }

    private fun pointers(action: Int) {
        fingers.forEachIndexed { slot, finger ->
            if (finger != null) surface.pointer(action, slot, finger.x, finger.y)
        }
    }

    private fun up(event: MotionEvent, index: Int) {
        val slot = fingers.indexOfFirst { it?.id == event.getPointerId(index) }
        if (slot < 0) return
        if (pinching) {
            if (slot < 2) {
                pinch(MotionEvent.ACTION_UP, 1f)
                pinching = false
                ended = true
                fingers.fill(null)
            }
            return
        }
        val at = local(event.getX(index), event.getY(index)) ?: return cancel()
        surface.pointer(MotionEvent.ACTION_UP, slot, at[0], at[1])
        fingers[slot] = null
        span = distance()
    }

    /** Ends the contacts. Neither the surface nor the page hears the rest of a touch that is still down. */
    fun cancel() {
        unwatch()
        if (pinching) pinch(MotionEvent.ACTION_CANCEL, 1f) else pointers(MotionEvent.ACTION_CANCEL)
        fingers.fill(null)
        pinching = false
        ended = true
    }
}
