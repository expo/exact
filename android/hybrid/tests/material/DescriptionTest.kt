package exact.android

import android.app.Activity
import android.view.accessibility.AccessibilityNodeInfo
import exact.android.images.ImageStore
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/** What a screen reader gets of an element beside its name. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [29, 36], manifest = Config.NONE, qualifiers = "w400dp-h800dp-mdpi")
class DescriptionTest {
    private val controller = Robolectric.buildActivity(Activity::class.java).setup()
    private val activity = controller.get()
    private val scene = SceneState()
    private val images = ImageStore(activity, activity.assets, HttpTransport({ error("No HTTP") }, false), { it }) {}
    private val page = FieldScrollLayout(activity)
    private val canvas = ExactCanvasView(
        activity, scene, TextMeasurer(1f), images, ExactVectorRenderer(activity.assets), ExactThemeState(),
        { _, _, _ -> }, { _, _ -> }, { _, _, _, _, _ -> }, {},
    )
    private val fields = ExactFieldHost(
        activity, activity.packageName, page, scene, canvas, onDispatchText = { _, _, _, _, _, _ -> },
        onDispatchEnd = { _, _, _, _, _, _ -> }, onDispatchFocus = { _, _, _, _ -> },
    )

    init {
        scene.roots = intArrayOf(1)
        node(1, 0, KIND_BOX).height = 700f
        page.addView(canvas)
        activity.setContentView(page)
        controller.windowFocusChanged(true)
    }

    @After fun finish() {
        images.shutdown()
        controller.pause().stop().destroy()
    }

    private fun node(id: Int, parent: Int, kind: Int, change: SceneNode.() -> Unit = {}) = SceneNode(id).apply {
        parentId = parent
        this.kind = kind
        width = 400f
        height = 40f
        y = 50f * (id - 2).coerceAtLeast(0)
        change()
        scene.nodes[id] = this
        scene.nodes[parent]?.let { it.children += id }
    }

    private fun update() {
        scene.revision++
        scene.axTopologyChanged = true
        canvas.onSceneUpdated()
        fields.sync(darkMode = false)
        shadowOf(activity.mainLooper).idle()
    }

    private fun info(id: Int): AccessibilityNodeInfo =
        checkNotNull(canvas.accessibilityNodeProvider.createAccessibilityNodeInfo(id))

    @Test
    fun aDescriptionLeavesTheNameAndTheHintOfAControlAlone() {
        val button = node(2, 1, KIND_BUTTON) { label = "Subscribe"; flags = FLAG_PRESSABLE }
        val field = node(3, 1, KIND_FIELD) { label = "Your name"; placeholder = "Name" }
        scene.editableIds.add(3)
        for (words in listOf("Free Sent daily", "Free Sent weekly", "")) {
            button.description = words
            field.description = words
            update()
            val input = fields.bindings.getValue(3).view.createAccessibilityNodeInfo()
            for (info in listOf(info(2), input)) assertEquals(words, info.tooltipText?.toString().orEmpty())
            assertEquals("Subscribe", info(2).contentDescription.toString())
            assertEquals("Your name", input.contentDescription.toString())
            assertEquals("Name", input.hintText.toString())
        }
        button.description = "Free"
        button.reset(2)
        assertEquals("", button.description)
    }
}
