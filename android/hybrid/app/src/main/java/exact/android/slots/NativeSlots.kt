package exact.android

import android.content.Context
import android.util.Log
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import exact.android.images.ImageStore
import java.nio.ByteBuffer
import kotlin.math.roundToInt

internal const val NATIVE_SLOTS = true

/** The width in pixels that a child has while it lies in the container of its card. */
private const val CARD_WIDTH = 0
private const val REFUSED = -1

/** Keeps the slotted children of a session. */
open class SlotOwner : CanvasOwner() {
    internal var slots: NativeSlots? = null
}

/** Every child that a page has given to a native view, and what the session makes and measures them with. */
internal class NativeSlots(
    val makeCanvas: (SlottedChild) -> ExactCanvasView,
    val makeFields: (SlottedChild) -> ExactFieldHost,
    /** Lays out the child at a width in pixels, or at the width of its card, and tells whether the engine refused. */
    val offer: (child: SlottedChild, width: Int, refused: () -> Unit) -> Unit,
    /** Runs a task after the current layout. */
    val post: (() -> Unit) -> Unit,
) {
    val shown = LinkedHashMap<Int, SlottedChild>(4)
}

/**
 * Shows one child. It answers a measure with the offered width and the last height from the engine.
 * A new width goes to the engine after the layout, and the answer asks for one more layout if the
 * size changes.
 */
internal class SlotView(context: Context) : FieldScrollLayout(context) {
    var onWidth: ((Int) -> Unit)? = null
    var onLeave: (() -> Unit)? = null
    private var knownWidth = 0
    private var knownHeight = 0

    /** Returns whether the size changed. */
    fun publish(width: Int, height: Int): Boolean {
        if (width == knownWidth && height == knownHeight) return false
        knownWidth = width
        knownHeight = height
        requestLayout()
        return true
    }

    override fun onDetachedFromWindow() {
        super.onDetachedFromWindow()
        onLeave?.invoke()
    }

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        val bounded = MeasureSpec.getMode(widthMeasureSpec) != MeasureSpec.UNSPECIFIED
        val width = if (bounded) MeasureSpec.getSize(widthMeasureSpec) else knownWidth
        if (bounded && width > 0) onWidth?.invoke(width)
        super.onMeasure(
            MeasureSpec.makeMeasureSpec(width, MeasureSpec.EXACTLY),
            MeasureSpec.makeMeasureSpec(resolveSize(knownHeight, heightMeasureSpec), MeasureSpec.EXACTLY),
        )
    }
}

/** A child with a canvas of its own, whose root is the node of the child. */
internal class SlottedChild(
    private val slots: NativeSlots,
    private val host: ExactNativeViewHost,
    private val container: ExactNativeContainer,
    val node: Int,
    val generation: Int,
) {
    /** The canvas that shows the card. */
    val within = host.canvasView
    val view = SlotView(container.context)
    val canvas = slots.makeCanvas(this)
    val fields = slots.makeFields(this)
    private var nested: ExactNativeViewHost? = null
    private var taken = false
    private var wanted = CARD_WIDTH
    private var sent = CARD_WIDTH
    private var posted = false

    val child = ExactSlotted(generation.toLong() shl 32 or (node.toLong() and 0xFFFFFFFFL)) { take() }

    init {
        view.addView(canvas, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
        view.onLeave = { container.slotLeft(view) }
        slots.shown[node] = this
        canvas.applyAuthoredScroll()
    }

    /** The dialog around the card, or 0 for the page. */
    fun windowRoot(): Int {
        val root = within.renderRootOverride
        return slots.shown[root]?.windowRoot() ?: root
    }

    /** Leaves the container of the card and any other parent that is not on screen. */
    private fun take(): View {
        val parent = view.parent as? ViewGroup
        if (parent === container || parent?.isAttachedToWindow == false) parent.removeView(view)
        if (view.parent == null) {
            view.layoutParams = ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT)
        }
        taken = true
        view.onWidth = ::want
        return view
    }

    fun giveBack() {
        view.onWidth = null
        (view.parent as? ViewGroup)?.removeView(view)
        taken = false
        want(CARD_WIDTH)
    }

    // A layout can measure at several widths. Only the last one goes to the engine.
    private fun want(width: Int) {
        if (width == wanted) return
        wanted = width
        send()
    }

    private fun send() {
        if (posted) return
        posted = true
        slots.post {
            posted = false
            val width = wanted
            if (slots.shown[node] === this && width != sent) {
                sent = width
                slots.offer(this, width) { if (sent == width) sent = REFUSED }
            }
        }
    }

    /** Returns whether the size changed. */
    fun publish(row: SceneNode, failClosed: Boolean): Boolean {
        if (sent == REFUSED) send()
        val resized = view.publish((row.width * canvas.density).roundToInt(), (row.height * canvas.density).roundToInt())
        if (nested == null && host.scene.nativeViewIds?.any { ExactNativeViewHost.belongsToRootSubtree(host.scene, it, node) } == true) {
            nested = host.createSheetHost(view, canvas)
            canvas.setNativeViewTransformListener { nested?.sync() }
        }
        nested?.sync(failClosed)
        return resized
    }

    /** Stacks the child in the container until the card places it. */
    fun stack(row: SceneNode) {
        if (taken) return
        val x = (row.x * canvas.density).roundToInt()
        val y = (row.y * canvas.density).roundToInt()
        val width = (row.width * canvas.density).roundToInt()
        val height = (row.height * canvas.density).roundToInt()
        val old = view.layoutParams as? FrameLayout.LayoutParams
        if (view.parent === container && old != null && old.leftMargin == x && old.topMargin == y &&
            old.width == width && old.height == height
        ) return
        val params = FrameLayout.LayoutParams(width, height)
        params.leftMargin = x
        params.topMargin = y
        if (view.parent == null) container.addView(view, params) else view.layoutParams = params
    }

    fun scrolled() {
        fields.sync(canvas.isDarkMode)
        nested?.sync()
    }

    fun retire() {
        if (slots.shown[node] === this) slots.shown.remove(node)
        view.onWidth = null
        (view.parent as? ViewGroup)?.removeView(view)
        nested?.onDestroy()
        fields.destroy()
        canvas.destroyGestures()
    }
}

/** The children of one native view. It outlives the instance that places them. */
internal class SlotCard {
    var children: Map<Int, SlottedChild> = emptyMap()
    var instance: ExactNativeInstance? = null
    var order: List<Long> = emptyList()
    var growth = 0
}

internal fun ExactNativeViewHost.assignSlots(binding: NativeBinding, failClosed: Boolean) {
    val slots = scene.slots ?: return
    val row = scene.nodes[binding.nodeId] ?: return
    if (binding.slots == null && row.children.isEmpty()) return
    val card = binding.slots ?: SlotCard().also { binding.slots = it }
    val instance = binding.instance
    val connecting = instance !== card.instance
    val old = LinkedHashMap(card.children)
    val next = LinkedHashMap<Int, SlottedChild>(row.children.size)
    for (id in if (PAINT_ORDER) row.readingChildren else row.children) {
        val node = scene.nodes[id] ?: continue
        val kept = old.remove(id)
        val mount = kept?.takeIf { it.generation == node.generation } ?: run {
            kept?.retire()
            SlottedChild(slots, this, binding.container, id, node.generation)
        }
        if (connecting && mount === kept) mount.giveBack()
        if (mount.publish(node, failClosed)) card.growth = 0
        next[id] = mount
    }
    for (gone in old.values) gone.retire()
    card.children = next
    val order = next.values.map { it.child.id }
    if (connecting || order != card.order) {
        card.order = order
        card.instance = instance
        card.growth = 0
        if (instance != null) tell(binding, instance, next.values.map { it.child })
    }
    for ((id, mount) in next) scene.nodes[id]?.let(mount::stack)
    binding.container.holdsSlots = next.isNotEmpty()
}

private fun ExactNativeViewHost.tell(binding: NativeBinding, instance: ExactNativeInstance, assigned: List<ExactSlotted>) {
    val wasDeferring = shared.deferringEvents
    shared.deferringEvents = true
    try {
        shared.moduleContext.captureTicketsOnFailure { instance.slotChange(assigned) }
        if (!wasDeferring) shared.flushPendingEvents()
    } catch (t: Throwable) {
        if (!wasDeferring) shared.discardPendingEvents()
        Log.e("Exact", ExactNativeViewHost.formatNativeViewErrorLog(binding.tag, "slotChange", t))
        throw sanitizedFailure(binding.tag, "slotChange", t)
    }
}

internal fun NativeBinding.retireSlots() {
    for (child in slots?.children?.values.orEmpty()) child.retire()
    slots = null
}

/** The fields of the children take note of their focus before the card drops it. */
internal fun NativeBinding.syncSlotFields() {
    for (child in slots?.children?.values.orEmpty()) child.fields.sync(child.canvas.isDarkMode)
}

internal fun NativeBinding.resetGrowth() {
    slots?.growth = 0
}

/**
 * Whether the card takes the size that its view reports. A height that grows with every answer at
 * one width never settles, so the second such growth in a row is refused.
 */
internal fun NativeBinding.allowsGrowth(last: Triple<Float, Float, Float?>?, next: Triple<Float, Float, Float?>): Boolean {
    val card = slots ?: return true
    if (last == null || next.first != last.first || next.second <= last.second) {
        card.growth = 0
        return true
    }
    card.growth++
    if (card.growth == 2) Log.w("Exact", "Stopped the repeated height growth of $tag")
    return card.growth <= 1
}

internal inline fun SceneState.eachSlot(act: (SlottedChild) -> Unit) {
    val shown = slots?.shown ?: return
    if (shown.isNotEmpty()) for (child in shown.values.toList()) act(child)
}

/** The slotted child that shows node [id], or null where a page or a dialog shows it. */
internal fun SceneState.slotOf(id: Int): SlottedChild? {
    val shown = slots?.shown ?: return null
    var at = nodes[id] ?: return null
    if (shown.isNotEmpty()) for (depth in 0 until MAX_SCENE_DEPTH) {
        shown[at.id]?.let { return it }
        if (at.isDialogRoot) return null
        at = nodes[at.parentId] ?: return null
    }
    return null
}

/** The root of the window around the surface of [root], which for a slotted child is that of its card. */
internal fun SceneState.windowRootOf(root: Int): Int = slots?.shown?.get(root)?.windowRoot() ?: root

internal fun SceneState.isSlotted(id: Int) = slots?.shown?.containsKey(id) == true

/** Scrolls the lists inside slotted children as [revealOn] does those of the page. */
internal fun ByteBuffer.revealInSlots(scene: SceneState, finalBatch: Boolean, inFront: ((root: Int) -> Boolean)?) {
    val start = position()
    scene.eachSlot {
        position(start)
        // The child is in front when the page or the dialog around its card is.
        val shows = inFront?.let { front -> { _: Int -> front(it.windowRoot()) } }
        it.canvas.revealRows(this, finalBatch, shows)
    }
}

/** The topmost child of the container that lies over its native view at the event, counting down from [from]. */
internal fun ViewGroup.slotAt(event: MotionEvent, from: Int): Int {
    for (i in from downTo 1) {
        val view = getChildAt(i)
        val x = event.x - view.left
        val y = event.y - view.top
        if (x >= 0 && y >= 0 && x < view.width && y < view.height) return i
    }
    return 0
}

internal fun ExactActivity.openSlots(
    page: ExactCanvasView,
    measurer: TextMeasurer,
    images: ImageStore,
    vectors: ExactVectorRenderer,
    makeFields: (FrameLayout, ExactCanvasView?, () -> Boolean) -> ExactFieldHost,
    onScroll: () -> Unit,
) {
    scene.slots = NativeSlots(
        makeCanvas = { child ->
            lateinit var canvas: ExactCanvasView
            canvas = ExactCanvasView(
                context = this@openSlots,
                scene = scene,
                measurer = measurer,
                images = images,
                vectors = vectors,
                themeState = themeState,
                onPress = ::dispatchPressOnOwner,
                onScrollReport = { node, offset -> dispatchScrollReportOnOwner(canvas, node, offset) },
                onGestureCommit = { revision, node, generation, kind, payload ->
                    dispatchGestureCommitOnOwner(canvas, revision, node, generation, kind, payload)
                },
                onLocalScroll = {
                    child.scrolled()
                    onScroll()
                },
            ).apply {
                isDarkMode = child.within.isDarkMode
                renderRootOverride = child.node
                // A tap beside the controls of the child belongs to the card.
                passThroughUnclaimedTouches = true
                if (PRESS_DETAIL || CONTEXT_MENUS || POINTER_EVENTS || PINCHES || FILE_DROPS) pressViewport = page
                isAnnouncementSurfaceActive = { child.within.isAnnouncementSurfaceActive() }
            }
            canvas
        },
        makeFields = { child ->
            makeFields(child.view, child.canvas) { child.within.fieldHost?.isSurfaceActive?.invoke() == true }
        },
        offer = { child, width, refused ->
            offerSlot(child, if (width == CARD_WIDTH) -1f else width / child.canvas.density, refused)
        },
        post = { task -> page.post(task) },
    )
}

private fun ExactActivity.offerSlot(child: SlottedChild, width: Float, refused: () -> Unit) {
    owner.post {
        val session = sessionHandle
        if (session == 0L) return@post
        when (SlotNative.offer(session, child.node, child.generation, width)) {
            1 -> drainOwner()
            0 -> {}
            else -> postOwnerResult { refused() }
        }
    }
}

internal object SlotNative {
    /** A negative [width] gives the child the width of its card again. */
    @JvmStatic external fun offer(handle: Long, node: Int, generation: Int, width: Float): Int
}
