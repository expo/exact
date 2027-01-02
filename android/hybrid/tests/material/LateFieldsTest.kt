package exact.android

import android.app.Activity
import android.os.Looper
import android.view.View.MeasureSpec
import exact.android.images.ImageStore
import java.time.Duration
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/** A field that the first screen does not show gets its editor after those that it shows (LLP 1172.003 E7). */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [29, 36], manifest = Config.NONE, qualifiers = "mdpi")
class LateFieldsTest {
    private val activity = Robolectric.buildActivity(Activity::class.java).setup().get()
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
    private val port = node(1, 0, KIND_BOX).apply { height = 200f; flags = FLAG_SCROLLS; contentHeight = 2_000f }
    private val near = field(2, 120f)
    private val far = field(3, 900f)

    private fun node(id: Int, parent: Int, what: Int) = SceneNode(id).apply {
        parentId = parent
        kind = what
        width = 200f
        height = 40f
        scene.nodes[id] = this
    }

    private fun field(id: Int, top: Float) = node(id, 1, KIND_FIELD).apply {
        y = top
        flags = FLAG_EDITABLE
        scene.editableIds.add(id)
    }

    private fun pass(ms: Long) = shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMillis(ms))

    private fun check(what: String, vararg made: SceneNode) =
        assertEquals(what, made.map { it.id }.toSet(), fields.bindings.keys.toSet())

    @Before fun open() {
        port.children = intArrayOf(near.id, far.id)
        scene.roots = intArrayOf(port.id)
        page.addView(canvas)
        activity.setContentView(page)
        val size = MeasureSpec.makeMeasureSpec(200, MeasureSpec.EXACTLY)
        page.measure(size, size)
        page.layout(0, 0, 200, 200)
        fields.sync(darkMode = false)
        check("The first screen", near)
    }

    @Test fun aFieldOutOfSightFollowsOnce() {
        // A scene that changes all the time puts it off no further.
        repeat(2) {
            pass(100)
            fields.sync(darkMode = false)
            fields.syncTransforms()
            check("Later scenes", near)
        }
        pass(100)
        check("The first screen has shown", near, far)
        field(4, 1_200f)
        fields.sync(darkMode = false)
        assertEquals("A later field waits for nothing", 3, fields.bindings.size)
    }

    @Test fun aScrollShowsIt() {
        port.scrollY = 850f
        fields.syncTransforms()
        check("It is in sight", near, far)
    }

    @Test fun whatNeedsItHasIt() {
        assertEquals(far.id, fields.editor(far.id)?.id)
        pass(300)
        check("Each once", near, far)
    }

    @Test fun aClosedPageMakesNone() {
        fields.destroy()
        pass(300)
        check("The page is gone")
    }
}
