package exact.android

import android.app.Activity
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.os.Looper
import android.view.MotionEvent
import android.view.View
import android.widget.FrameLayout
import android.widget.LinearLayout
import exact.android.images.ImageStore
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.time.Duration
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

private const val PAGE = 1
private const val CARD = 2
private const val LIST = 3
private const val BUTTON = 4
private const val FIELD = 5
private const val SHEET = 10

/** The children of a column of Android's own, in a page that scrolls or in a sheet. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [29, 36], manifest = Config.NONE, qualifiers = "w400dp-h800dp-mdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class SlottedChildTest {
    private class Column(events: ExactNativeEvents, context: Context) : ExactNativeInstance(events) {
        override val view = LinearLayout(context).apply { orientation = LinearLayout.VERTICAL }
        var fails = false

        override fun setProps(props: Map<String, String>) {}

        override fun slotChange(assigned: List<ExactSlotted>) {
            check(!fails) { "the app failed" }
            view.removeAllViews()
            for (child in assigned) view.addView(child.view)
        }
    }

    private val activity = Robolectric.buildActivity(ExactActivity::class.java).get()
    private val window = Robolectric.buildActivity(Activity::class.java).setup()
    private val scene = SceneState()
    private val images = ImageStore(activity, activity.assets, HttpTransport({ error("No HTTP") }, false), { it }) {}
    private val measurer = TextMeasurer(1f)
    private val vectors = ExactVectorRenderer(activity.assets)
    private val theme = ExactThemeState()
    private val pressed = ArrayList<Int>()
    private var dark = false
    private val cards = ArrayList<Column>()
    private val rootLayout = FieldScrollLayout(window.get())
    private val page = canvas()
    private val image = Bitmap.createBitmap(400, 800, Bitmap.Config.ARGB_8888)
    private val card get() = cards.last()

    private fun canvas() = ExactCanvasView(
        window.get(), scene, measurer, images, vectors, theme,
        { _, id, _ -> pressed += id }, { _, _ -> }, { _, id, _, _, _ -> pressed += id }, {},
    )

    private fun fields(root: FrameLayout, on: ExactCanvasView?) = ExactFieldHost(
        activity, activity.packageName, root, scene, on, { true },
        onDispatchText = { _, _, _, _, _, _ -> },
        onDispatchEnd = { _, _, _, _, _, _ -> }, onDispatchFocus = { _, _, _, _ -> },
    )

    private val host = ExactNativeViewHost(
        context = window.get(), packageName = activity.packageName, rootLayout = rootLayout, scene = scene,
        canvasView = page, onNativeEvent = { _, _, _, _, _ -> },
        moduleFactory = { context ->
            object : ExactModule(context) {
                override val views = mapOf("column" to ExactNativeFactory { _, _, events ->
                    Column(events, window.get()).also(cards::add)
                })
            }
        },
    )
    private val dialogs = ExactDialogHost(
        activity, scene, measurer, images, vectors, theme, OwnerGate("SlottedChildTest"),
        handleProvider = { 0L }, nowMsProvider = { 0L }, onDrainOwner = {}, onPress = { _, _, _ -> },
        onScrollReport = { _, _, _ -> }, onGestureCommit = { _, _, _, _, _, _ -> },
        onCreateSheetFieldHost = { root, canvas, _ -> fields(root, canvas) },
        onCreateSheetNativeViewHost = { card, canvas -> host.createSheetHost(card, canvas) },
        onSheetLocalScroll = {}, hostCanvas = { page },
    )

    init {
        rootLayout.addView(page)
        window.get().setContentView(rootLayout)
        window.windowFocusChanged(true)
        dialogs.onActivityActiveChanged(true)
        scene.slots = NativeSlots(
            makeCanvas = { child ->
                canvas().apply {
                    renderRootOverride = child.node
                    passThroughUnclaimedTouches = true
                }
            },
            makeFields = { child -> fields(child.view, child.canvas) },
            offer = { child, width, _ ->
                scene.nodes.getValue(child.node).width = if (width == 0) 400f else width.toFloat()
                publish()
            },
            post = { task -> page.post(task) },
        )
    }

    @After fun finish() {
        scene.nodes[SHEET]?.let { showSheet(open = 0) }
        host.onDestroy()
        images.shutdown()
        window.pause().stop().destroy()
    }

    private fun node(id: Int, parent: Int, top: Float, h: Float, what: Int, vararg ids: Int) = SceneNode(id).apply {
        parentId = parent
        kind = what
        y = top
        width = 400f
        height = h
        children = ids
        generation = 1
        scene.nodes[id] = this
    }

    /** A card with a list, a button and a field below 100 units of a root that scrolls. */
    private fun build(root: Int) {
        node(root, 0, 0f, 800f, KIND_BOX, CARD).apply {
            flags = FLAG_SCROLLS or if (root == SHEET) FLAG_DIALOG_ROOT else 0
            contentHeight = 2000f
        }
        node(CARD, root, 100f, 300f, KIND_NATIVE_VIEW, LIST, BUTTON, FIELD)
        node(LIST, CARD, 0f, 100f, KIND_BOX).apply {
            flags = FLAG_DIALOG_ROOT or FLAG_SCROLLS
            contentHeight = 900f
        }
        node(BUTTON, CARD, 100f, 100f, KIND_PRESSABLE).flags = FLAG_DIALOG_ROOT or FLAG_PRESSABLE
        node(FIELD, CARD, 200f, 100f, KIND_FIELD).flags = FLAG_DIALOG_ROOT
        scene.editableIds += FIELD
        scene.roots = intArrayOf(root)
        scene.nativeViewIds = hashSetOf(CARD)
        host.applyTail(ByteBuffer.allocate(64).order(ByteOrder.LITTLE_ENDIAN).apply {
            putInt(NATIVE_VIEW_TAIL_MAGIC).put(1).putInt(0).putInt(1)
            putInt(CARD).putInt(6).put("column".toByteArray()).putInt(2).put("{}".toByteArray())
            flip()
        }, deltaWhole = true)
    }

    private fun publish(layout: Boolean = true): Throwable? {
        scene.revision++
        if (layout) {
            scene.nativeViewLayoutSeq++
            scene.nativeViewTopologySeq++
        }
        val failure = host.publishScene(scene.revision, whole = false, onCanvasUpdated = {}, onSyncDialogs = {
            if (scene.nodes[SHEET] != null) dialogs.sync(dark, commands = null)
        })
        host.shared.flushPendingEvents()
        if (failure != null) return failure
        scene.eachSlot { it.fields.sync(it.canvas.isDarkMode) }
        page.onSceneUpdated()
        return null
    }

    private fun settle() = repeat(3) {
        shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMillis(100))
        rootLayout.draw(Canvas(image))
    }

    private fun showSheet(open: Int) {
        dialogs.applyTail(ByteBuffer.allocate(128).order(ByteOrder.LITTLE_ENDIAN).apply {
            putInt(ExactDialogHost.DIALOG_TAIL_MAGIC).putInt(1).putInt(SHEET).putInt(1)
            put(1).put(1).put(2).put(open.toByte()).put(0).putInt(0).put(0)
            repeat(3) { putInt(0) }
            putInt(0)
            if (open != 0) putInt(1).putInt(SHEET) else putInt(0)
            flip()
        })
        publish()
        settle()
    }

    private fun slot(id: Int) = scene.slots!!.shown.getValue(id)

    private fun touch(view: View, action: Int, y: Float) {
        val event = MotionEvent.obtain(1, 20, action, 50f, y, 0)
        view.dispatchTouchEvent(event)
        event.recycle()
    }

    @Test fun aDragInAListScrollsItAndADragOnAButtonScrollsThePage() {
        build(PAGE)
        publish()
        settle()
        touch(rootLayout, MotionEvent.ACTION_DOWN, 180f)
        for (y in listOf(150f, 130f)) touch(rootLayout, MotionEvent.ACTION_MOVE, y)
        touch(rootLayout, MotionEvent.ACTION_UP, 130f)
        assertTrue("the list", scene.nodes.getValue(LIST).scrollY > 0f)
        assertEquals("the page", 0f, scene.nodes.getValue(PAGE).scrollY)

        val at = scene.nodes.getValue(LIST).scrollY
        touch(rootLayout, MotionEvent.ACTION_DOWN, 280f)
        for (y in listOf(250f, 230f)) touch(rootLayout, MotionEvent.ACTION_MOVE, y)
        touch(rootLayout, MotionEvent.ACTION_UP, 230f)
        assertTrue("the page", scene.nodes.getValue(PAGE).scrollY > 0f)
        assertEquals("the list", at, scene.nodes.getValue(LIST).scrollY)
        settle()
        assertEquals("presses", emptyList<Int>(), pressed)
    }

    @Test fun aCardThatRefusesItsChildrenRefusesTheSceneAndComesBack() {
        build(PAGE)
        publish()
        settle()
        card.fails = true
        scene.nodes.getValue(CARD).children = intArrayOf(BUTTON, LIST, FIELD)
        val failure = publish()
        assertTrue("$failure", failure is SanitizedNativeViewException)
        assertTrue("children after the refusal", scene.slots!!.shown.isEmpty())
        // A scroll can ask for a sync before the next scene.
        host.sync()
        settle()
        build(PAGE)
        assertNull(publish())
        settle()
        assertEquals(3, card.view.childCount)
        assertTrue(slot(BUTTON).view.isAttachedToWindow)
    }

    @Test fun aChildInASheetHasItsFieldAndFollowsTheScheme() {
        build(SHEET)
        showSheet(open = 1)
        val sheet = dialogs.presented.getValue(SHEET)
        val canvas = sheet.sheetCanvas!!
        fun place(): List<Int> {
            val edit = slot(FIELD).fields.bindings.getValue(FIELD).view
            assertTrue(edit.isAttachedToWindow)
            val at = IntArray(2).also(edit::getLocationOnScreen)
            val card = IntArray(2).also(card.view::getLocationOnScreen)
            return listOf(at[1] - card[1], edit.width, edit.height)
        }
        assertEquals(listOf(200, 400, 100), place())
        canvas.applyScrollStep(scene.nodes.getValue(SHEET), ExactCanvasView.ScrollStepResult(0f, 60f))
        settle()
        assertEquals("after a scroll", listOf(200, 400, 100), place())
        sheet.sheetBackdrop!!.requestApplyInsets()
        settle()
        assertEquals("after insets", listOf(200, 400, 100), place())

        for (next in listOf(true, false, true)) {
            dark = next
            dialogs.onThemeChanged(next, syncingDialogs = true)
            assertNull(publish(layout = false))
            assertEquals("the sheet", next, canvas.isDarkMode)
            assertEquals("its child", next, slot(BUTTON).canvas.isDarkMode)
        }
    }
}
