package exact.android

import android.app.Activity
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Rect
import android.os.Looper
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import exact.android.images.ImageStore
import exact.local.card.exactModule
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
private const val BUTTON = 3
private const val FIELD = 4

/** The Compose card of `fixtures/slots` lays out, presses and edits the children that a page gives it. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [29, 36], manifest = Config.NONE, qualifiers = "w400dp-h800dp-mdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class SlottedCardTest {
    private val controller = Robolectric.buildActivity(Activity::class.java).setup()
    private val activity = controller.get()
    private val scene = SceneState()
    private val images = ImageStore(activity, activity.assets, HttpTransport({ error("No HTTP") }, false), { it }) {}
    private val page = FieldScrollLayout(activity)
    private val pressed = ArrayList<Int>()
    private val typed = ArrayList<String>()
    private val events = ArrayList<String>()
    private val offers = ArrayList<Pair<Int, Int>>()
    private val canvas = canvas()
    private val image = Bitmap.createBitmap(400, 800, Bitmap.Config.ARGB_8888)
    private val host: ExactNativeViewHost

    private fun canvas() = ExactCanvasView(
        activity, scene, TextMeasurer(1f), images, ExactVectorRenderer(activity.assets), ExactThemeState(),
        { _, id, _ -> pressed += id }, { _, _ -> }, { _, id, _, _, _ -> pressed += id }, {},
    )

    init {
        page.addView(canvas)
        activity.setContentView(page)
        controller.windowFocusChanged(true)
        node(PAGE, 0, 400f, 800f, KIND_BOX, CARD)
        node(CARD, PAGE, 320f, 340f, KIND_NATIVE_VIEW, BUTTON, FIELD)
        node(BUTTON, CARD, 320f, 64f, KIND_PRESSABLE).apply {
            flags = FLAG_DIALOG_ROOT or FLAG_PRESSABLE
            role = ROLE_BUTTON
            label = "Exact: add one"
        }
        node(FIELD, CARD, 320f, 44f, KIND_FIELD).flags = FLAG_DIALOG_ROOT
        scene.editableIds += FIELD
        scene.roots = intArrayOf(PAGE)
        scene.nativeViewIds = hashSetOf(CARD)
        scene.slots = NativeSlots(
            makeCanvas = { child ->
                canvas().apply {
                    renderRootOverride = child.node
                    passThroughUnclaimedTouches = true
                }
            },
            makeFields = { child ->
                ExactFieldHost(
                    activity, activity.packageName, child.view, scene, child.canvas, { true },
                    onDispatchText = { _, _, _, value, _, _ -> typed += value },
                    onDispatchEnd = { _, _, _, _, _, _ -> }, onDispatchFocus = { _, _, _, _ -> },
                )
            },
            offer = { child, width, _ ->
                offers += child.node to width
                val row = scene.nodes.getValue(child.node)
                row.width = if (width == 0) scene.nodes.getValue(CARD).width else width.toFloat()
                if (child.node == BUTTON) row.height = row.width / 5
                update()
            },
            post = { task -> canvas.post(task) },
        )
        host = ExactNativeViewHost(
            context = activity, packageName = activity.packageName, rootLayout = page, scene = scene,
            canvasView = canvas, onNativeEvent = { _, _, _, _, payload -> events += payload },
            moduleFactory = ::exactModule,
        )
        props("Count: 0", whole = true)
        settle()
    }

    @After fun finish() {
        host.onDestroy()
        images.shutdown()
        controller.pause().stop().destroy()
    }

    private fun node(id: Int, parent: Int, w: Float, h: Float, what: Int, vararg ids: Int) = SceneNode(id).apply {
        parentId = parent
        kind = what
        width = w
        height = h
        children = ids
        generation = 1
        scene.nodes[id] = this
    }

    private fun props(title: String, whole: Boolean = false) {
        val tag = "compose-card".toByteArray()
        val json = """{"title":"$title"}""".toByteArray()
        host.applyTail(ByteBuffer.allocate(128).order(ByteOrder.LITTLE_ENDIAN).apply {
            putInt(NATIVE_VIEW_TAIL_MAGIC).put(if (whole) 1 else 0).putInt(0).putInt(1)
            putInt(CARD).putInt(tag.size).put(tag).putInt(json.size).put(json)
            flip()
        }, deltaWhole = whole)
        update()
    }

    private fun update() {
        scene.revision++
        scene.nativeViewLayoutSeq++
        scene.nativeViewTopologySeq++
        host.sync(failClosed = true)
        canvas.onSceneUpdated()
        scene.eachSlot { it.fields.sync(false) }
    }

    /** Compose lays out a child that asks for it when it next draws. */
    private fun settle() = repeat(3) {
        shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMillis(100))
        page.draw(Canvas(image))
    }

    private fun slot(id: Int) = scene.slots!!.shown.getValue(id)

    /** The place of a view in the page. */
    private fun box(view: View) = Rect(0, 0, view.width, view.height).also { page.offsetDescendantRectToMyCoords(view, it) }

    private fun tap(x: Int, y: Int) {
        for (action in listOf(MotionEvent.ACTION_DOWN, MotionEvent.ACTION_UP)) {
            val event = MotionEvent.obtain(1, 1, action, x.toFloat(), y.toFloat(), 0)
            page.dispatchTouchEvent(event)
            event.recycle()
        }
        settle()
    }

    // Compose keeps the main thread of the first test in a process, so all steps share one test.
    @Test fun composeHoldsTheChildrenOfThePage() {
        placesTheChildrenAtTheWidthOfTheColumn()
        answersBothButtons()
        takesTextInAField()
        closesTheGapOfAChildThatLeaves()
    }

    private fun placesTheChildrenAtTheWidthOfTheColumn() {
        val button = box(slot(BUTTON).view)
        val field = box(slot(FIELD).view)
        assertEquals(20, button.left)
        assertEquals(280 to 56, button.width() to button.height())
        assertEquals(280 to 44, field.width() to field.height())
        assertEquals("the gap of the column", 12, field.top - button.bottom)
        assertEquals(listOf(BUTTON to 280, FIELD to 280), offers)

        scene.nodes.getValue(CARD).width = 220f
        update()
        settle()
        assertEquals(180 to 36, slot(BUTTON).view.width to slot(BUTTON).view.height)
        assertEquals(12, box(slot(FIELD).view).top - box(slot(BUTTON).view).bottom)
        assertEquals("one offer for each child and width", 4, offers.size)
    }

    private fun answersBothButtons() {
        val button = box(slot(BUTTON).view)
        tap(button.centerX(), button.centerY())
        assertEquals(listOf(BUTTON), pressed)
        assertTrue("Compose heard the press of the page's button: $events", events.isEmpty())
        tap(button.left + 40, box(slot(FIELD).view).bottom + 12 + 24)
        assertEquals(listOf(BUTTON), pressed)
        assertEquals(1, events.count { "\"add\"" in it })
        props("Count: 2")
        settle()
        assertEquals("a new title keeps the children", button, box(slot(BUTTON).view))
    }

    private fun takesTextInAField() {
        val edit = slot(FIELD).fields.bindings.getValue(FIELD).view
        assertEquals(box(slot(FIELD).view), box(edit))
        val field = box(edit)
        tap(field.centerX(), field.centerY())
        assertTrue("a tap focuses the field", edit.isFocused)
        edit.append("Ada")
        assertEquals("Ada", typed.last())
    }

    private fun closesTheGapOfAChildThatLeaves() {
        val gone = slot(BUTTON).view
        val top = box(gone).top
        scene.nodes.getValue(CARD).children = intArrayOf(FIELD)
        scene.nodes.remove(BUTTON)
        update()
        settle()
        assertNull("the card keeps the view", gone.parent)
        assertEquals(top, box(slot(FIELD).view).top)

        node(BUTTON, CARD, 320f, 64f, KIND_PRESSABLE).apply {
            flags = FLAG_DIALOG_ROOT or FLAG_PRESSABLE
            generation = 2
        }
        scene.nodes.getValue(CARD).children = intArrayOf(FIELD, BUTTON)
        update()
        settle()
        assertEquals(180 to 36, slot(BUTTON).view.width to slot(BUTTON).view.height)
        assertEquals(12, box(slot(BUTTON).view).top - box(slot(FIELD).view).bottom)
        assertTrue((slot(BUTTON).view.parent as ViewGroup).isAttachedToWindow)
    }
}
