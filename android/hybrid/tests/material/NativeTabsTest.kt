package exact.android

import android.app.Activity
import android.content.pm.ApplicationInfo
import android.content.res.Configuration
import android.graphics.Insets
import android.os.Build
import android.os.Looper
import android.os.SystemClock
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import android.view.View.MeasureSpec
import android.view.WindowInsets
import android.widget.EditText
import android.widget.FrameLayout
import com.google.android.material.bottomnavigation.BottomNavigationView
import org.junit.After
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [29, 36, 37], manifest = Config.NONE, qualifiers = "w393dp-h820dp-mdpi")
class NativeTabsTest {
    private val controller = Robolectric.buildActivity(Activity::class.java).setup()
    private val activity = controller.get()
    private val page = FrameLayout(activity)
    private val draft = EditText(activity)
    private val scene = SceneState()
    private val sent = mutableListOf<Int>()
    private val posted = ArrayDeque<() -> Unit>()
    private val press = NativePress(scene, { true }, posted::addLast) { _, id, _ -> sent.add(id) }
    private val root = ExactControls(page, scene, press)
    private val samples = mutableListOf<WindowSample>()
    private val row = SceneNode(1).apply {
        role = ROLE_TABLIST
        children = intArrayOf(10, 20, 30)
    }

    init {
        page.addView(draft)
        activity.setContentView(root)
        controller.windowFocusChanged(true)
        draft.setText("Sample")
        draft.requestFocus()
        draft.setSelection(2, 4)
        shadowOf(Looper.getMainLooper()).idle()
        ExactWindowInsets(activity, 1f, samples::add).attach(page)
        scene.nodes[1] = row
        scene.roots = intArrayOf(1)
        for ((i, id) in row.children.withIndex()) {
            scene.nodes[id] = SceneNode(id).apply {
                role = ROLE_TAB
                parentId = 1
                x = 131f * i
                width = 131f
                height = 56f
                flags = FLAG_PRESSABLE or if (i == 0) FLAG_AX_SELECTED else 0
                label = listOf("Today", "Week", "Month")[i]
                children = intArrayOf(id + 1)
            }
            scene.nodes[id + 1] = SceneNode(id + 1).apply {
                parentId = id
                kind = KIND_IMAGE
                width = 22f
                height = 22f
                imageUrl = "exact-vec:0,0,10,10,1:M0,0;L8,0;L8,8;Z;"
            }
        }
    }

    @After fun finish() { controller.pause().stop().destroy() }

    @Suppress("DEPRECATION")
    private fun layout(keyboard: Int, width: Int = 393, height: Int = 820) {
        val builder = WindowInsets.Builder()
        if (Build.VERSION.SDK_INT >= 30) {
            builder.setInsets(WindowInsets.Type.statusBars(), Insets.of(0, 24, 0, 0))
            builder.setInsets(WindowInsets.Type.navigationBars(), Insets.of(0, 0, 0, 24))
            builder.setInsets(WindowInsets.Type.ime(), Insets.of(0, 0, 0, keyboard))
            builder.setVisible(WindowInsets.Type.ime(), keyboard > 0)
        } else builder.setSystemWindowInsets(Insets.of(0, 24, 0, maxOf(24, keyboard)))
        root.dispatchApplyWindowInsets(builder.build())
        fun fixed(n: Int) = MeasureSpec.makeMeasureSpec(n, MeasureSpec.EXACTLY)
        root.measure(fixed(width), fixed(height))
        root.layout(0, 0, width, height)
        page.viewTreeObserver.dispatchOnPreDraw()
    }

    @Test fun onlyTheProjectedRowMovesToMaterial() {
        root.sync()
        check(!row.nativeControl && root.childCount == 1)
        scene.tabBar = row.id
        root.sync()
        layout(0)
        val bar = root.getChildAt(1) as BottomNavigationView
        check(row.nativeControl && page.bottom == bar.top && bar.bottom == root.height)
        check(bar.selectedItemId == 10 && bar.menu.getItem(0).icon != null)
        val next = bar.findViewById<View>(20)
        check(next.createAccessibilityNodeInfo().contentDescription == "Week")
        check(next.requestFocusFromTouch())
        next.performClick()
        posted.removeFirst()()
        check(sent == listOf(20) && bar.selectedItemId == 10)
        next.performClick()
        bar.findViewById<View>(30).performClick()
        scene.nodes.getValue(10).flags = FLAG_PRESSABLE
        scene.nodes.getValue(20).flags = FLAG_PRESSABLE or FLAG_AX_SELECTED
        root.sync()
        check(root.getChildAt(1) === bar && next.hasFocus())
        check(bar.selectedItemId == 20 && next.isSelected)
        while (posted.isNotEmpty()) posted.removeFirst()()
        check(sent == listOf(20, 30))
        next.performClick()
        posted.removeFirst()()
        check(sent == listOf(20, 30, 20))
        scene.tabBar = 0
        root.sync()
        next.performClick()
        check(!row.nativeControl && root.childCount == 1 && posted.isEmpty() && sent == listOf(20, 30, 20))
    }

    @Test fun anAccessibilityClickSupersedesAHeldKeyOnAnotherTab() {
        scene.tabBar = row.id
        root.sync()
        layout(0)
        val bar = root.getChildAt(1) as BottomNavigationView
        check(bar.findViewById<View>(20).requestFocusFromTouch())
        SystemClock.sleep(2)
        val start = SystemClock.uptimeMillis()
        fun key(action: Int) = root.dispatchKeyEvent(
            KeyEvent(start, SystemClock.uptimeMillis(), action, KeyEvent.KEYCODE_ENTER, 0)
        )
        check(key(KeyEvent.ACTION_DOWN))
        check(bar.findViewById<View>(30).performAccessibilityAction(
            android.view.accessibility.AccessibilityNodeInfo.ACTION_CLICK, null))
        key(KeyEvent.ACTION_UP)
        shadowOf(Looper.getMainLooper()).idle()
        check(posted.size == 1)
        posted.removeFirst()()
        check(sent == listOf(30)) { "Expected only the spoken tab, got $sent" }
    }

    /** The engine paints a symbol after its caption and gives display:none an empty, covered frame. */
    private fun part(id: Int, tab: Int, type: Int, change: SceneNode.() -> Unit) {
        scene.nodes[id] = SceneNode(id).apply {
            parentId = tab
            kind = type
            width = 40f
            height = 16f
            change()
        }
    }

    @Test fun theBarFollowsTheAuthoredOrderAndLeavesOutHiddenParts() {
        for (id in listOf(10, 20)) {
            part(id + 2, id, KIND_TEXT) { text = if (id == 10) "Workout" else "Teams" }
            part(id + 3, id, KIND_BOX) {
                children = intArrayOf(id + 4)
                if (id == 10) { flags = FLAG_COVERED; width = 0f; height = 0f }
            }
            part(id + 4, id + 3, KIND_TEXT) { text = "7" }
            scene.nodes.getValue(id).apply {
                label = ""
                children = intArrayOf(id + 2, id + 1, id + 3)
                sourceChildren = intArrayOf(id + 1, id + 2, id + 3)
            }
        }
        row.children = intArrayOf(20, 10, 30)
        row.sourceChildren = intArrayOf(10, 20, 30)
        scene.nodes.getValue(30).apply { flags = FLAG_COVERED; width = 0f; height = 0f }
        scene.tabBar = row.id
        root.sync()
        check(row.nativeControl) { "An authored image and caption stayed on the canvas" }
        val bar = root.getChildAt(1) as BottomNavigationView
        val titles = (0 until bar.menu.size()).map { bar.menu.getItem(it).title.toString() }
        check(titles == listOf("Workout", "Teams")) { "The bar shows $titles" }
        check(bar.getBadge(10) == null) { "The bar shows a hidden badge" }
        check(bar.getBadge(20)?.text == "7")
    }

    @Test fun theBarFollowsSelectionAndDisplaySettings() {
        scene.nodes[2] = SceneNode(2).apply { children = intArrayOf(row.id) }
        row.parentId = 2
        scene.axTopologyChanged = false
        scene.nodes.getValue(2).renderDirty = false
        scene.tabBar = row.id
        root.sync()
        check(scene.axTopologyChanged && scene.nodes.getValue(2).renderDirty) { "The canvas kept the drawn row" }
        val bar = root.getChildAt(1) as BottomNavigationView
        for (selected in listOf(20, 10, 30, 20)) {
            for (id in row.children) {
                scene.nodes.getValue(id).flags = FLAG_PRESSABLE or if (id == selected) FLAG_AX_SELECTED else 0
            }
            root.sync()
            val back = row.children.filter { id ->
                bar.findViewById<View>(id).createAccessibilityNodeInfo().actionList
                    .any { it.label?.startsWith("Return to") == true }
            }
            check(back == listOf(selected)) { "Tab $selected is selected; $back offer to return" }
        }
        check(root.getChildAt(1) === bar)
        val config = Configuration(activity.resources.configuration).apply { fontScale = 1.5f }
        @Suppress("DEPRECATION")
        activity.resources.updateConfiguration(config, activity.resources.displayMetrics)
        root.dispatchConfigurationChanged(config)
        check(root.childCount == 2 && root.getChildAt(1) !== bar) { "The bar kept the old font scale" }
    }

    @Test fun tabsTheViewCannotShowStayDrawn() {
        scene.tabBar = row.id
        val icon = scene.nodes.getValue(21)
        val symbol = icon.imageUrl
        icon.imageUrl = "assets/icons/week.png"
        root.sync()
        check(!row.nativeControl) { "The bar dropped a picture" }
        icon.imageUrl = symbol
        for ((i, id) in row.children.withIndex()) scene.nodes.getValue(id).x = 131f * (2 - i)
        root.sync()
        check(!row.nativeControl) { "Android would show these tabs in the opposite order" }
        activity.applicationInfo.flags = activity.applicationInfo.flags or ApplicationInfo.FLAG_SUPPORTS_RTL
        root.sync()
        check(row.nativeControl && root.getChildAt(1).layoutDirection == View.LAYOUT_DIRECTION_RTL)
    }

    @Test fun aRowThatHidesOnTheShorterPageStaysDrawn() {
        val window = SceneNode(2).apply { children = intArrayOf(row.id) }
        scene.nodes[window.id] = window
        scene.roots = intArrayOf(window.id)
        layout(0)
        fun page(height: Float, shown: Boolean): Boolean {
            window.height = height
            scene.tabBar = if (shown) row.id else 0
            root.sync()
            return row.nativeControl
        }
        check(page(820f, true))
        check(!page(756f, false))
        check(!page(820f, true)) { "The bar and the row would alternate" }
        check(!page(820f, false) && page(820f, true)) { "An app could not show its tabs again" }
        check(!page(756f, false) && page(756f, true)) { "Tabs stayed drawn before the page grew" }
        check(!page(756f, false) && !page(820f, true))
        layout(0, 820, 393)
        check(page(393f, true)) { "Rotation kept the tabs drawn" }
    }

    @Test fun aHeldKeyKeepsEditingTheFocusedField() {
        scene.tabBar = row.id
        root.sync()
        layout(0)
        draft.setSelection(6)
        SystemClock.sleep(2)
        val start = SystemClock.uptimeMillis()
        for (repeat in 0..2) {
            root.dispatchKeyEvent(KeyEvent(start, SystemClock.uptimeMillis(), KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_DEL, repeat))
            root.interrupt() // The activity retires presses when a field sends its text.
        }
        check(draft.text.toString() == "Sam") { "Held Delete left ${draft.text}" }
    }

    @Test fun thePageKeepsItsOwnTouches() {
        val seen = mutableListOf<Int>()
        val content = View(activity).apply {
            setOnTouchListener { _, event ->
                seen.add(event.actionMasked)
                true
            }
        }
        page.addView(content)
        scene.tabBar = row.id
        root.sync()
        layout(0)
        val bar = root.getChildAt(1)
        fun touch(action: Int, start: Long, vararg ys: Float) {
            val properties = Array(ys.size) { MotionEvent.PointerProperties().apply { id = it } }
            val points = Array(ys.size) { i -> MotionEvent.PointerCoords().apply { x = 40f * (i + 1); y = ys[i] } }
            val event = MotionEvent.obtain(start, SystemClock.uptimeMillis(), action, ys.size, properties, points,
                0, 0, 1f, 1f, 0, 0, 0, 0)
            root.dispatchTouchEvent(event)
            event.recycle()
        }
        val second = MotionEvent.ACTION_POINTER_DOWN or (1 shl MotionEvent.ACTION_POINTER_INDEX_SHIFT)
        val queued = SystemClock.uptimeMillis()
        SystemClock.sleep(2)
        root.interrupt()
        touch(MotionEvent.ACTION_DOWN, queued, 200f)
        check(seen == listOf(MotionEvent.ACTION_DOWN)) { "A field edit dropped a page touch" }
        touch(second, queued, 200f, 300f)
        check(seen.last() == MotionEvent.ACTION_POINTER_DOWN) { "The page lost its second finger" }
        touch(MotionEvent.ACTION_CANCEL, queued, 200f, 300f)
        SystemClock.sleep(2)
        val next = SystemClock.uptimeMillis()
        touch(MotionEvent.ACTION_DOWN, next, 200f)
        touch(second, next, 200f, bar.top + 20f)
        check(seen.last() == MotionEvent.ACTION_CANCEL && posted.isEmpty()) { "A finger on the bar joined a page gesture" }

        // A finger that landed on a tab cannot press what the page shows there later.
        SystemClock.sleep(2)
        val tapped = SystemClock.uptimeMillis()
        val y = bar.top + 20f
        SystemClock.sleep(2)
        scene.tabBar = 0
        root.sync()
        layout(0)
        seen.clear()
        touch(MotionEvent.ACTION_DOWN, tapped, y)
        check(MotionEvent.ACTION_DOWN !in seen) { "A touch meant for a tab reached the page" }
        touch(MotionEvent.ACTION_CANCEL, tapped, y)
        SystemClock.sleep(2)
        val held = SystemClock.uptimeMillis()
        touch(MotionEvent.ACTION_DOWN, held, 200f)
        SystemClock.sleep(ViewConfiguration.getDoubleTapTimeout() + 50L)
        touch(second, held, 200f, y)
        check(seen.last() == MotionEvent.ACTION_POINTER_DOWN) { "An old tap ended a page gesture" }
        touch(MotionEvent.ACTION_CANCEL, held, 200f, y)
        val fresh = SystemClock.uptimeMillis()
        touch(MotionEvent.ACTION_DOWN, fresh, y)
        check(seen.last() == MotionEvent.ACTION_DOWN) { "The page lost the space the bar left" }
    }

    @Test fun lastRowMeetsTheBarOrKeyboardAfterRotation() {
        scene.tabBar = row.id
        row.height = 56f
        root.sync()
        val bar = root.getChildAt(1) as BottomNavigationView
        for (slot in listOf(0, 56, 0)) {
            row.flags = FLAG_TAB_BAR or if (slot > 0) FLAG_TAB_SLOT else 0
            root.sync()
            for ((w, h, ime) in listOf(Triple(393, 820, 0), Triple(393, 820, 328),
                                      Triple(820, 393, 194), Triple(820, 393, 0))) {
                layout(ime, w, h)
                check(root.childCount == 2 && root.getChildAt(1) === bar && bar.bottom == h)
                val window = samples.last()
                val last = window.height - maxOf(window.bottom, window.keyboard) - slot
                check(last == minOf(bar.top, h - ime).toFloat()) { "Last row ends at $last with $slot reserved, $window" }
            }
        }
    }

    @Test fun theKeyboardAndPageResizeInOneSample() {
        scene.tabBar = row.id
        root.sync()
        val bar = root.getChildAt(1)
        bar.layoutParams = bar.layoutParams.apply { height = 62 }
        layout(328)
        fun WindowSample.usable() = height - top - maxOf(bottom, keyboard)
        check(page.height == 758 && samples.last().usable() == 468f) { samples.toString() }
        samples.clear()
        scene.tabBar = 0
        root.sync()
        layout(328)
        check(samples.map { it.usable() } == listOf(468f)) { samples.toString() }
        check(draft.isFocused && draft.selectionStart == 2 && draft.selectionEnd == 4)
    }
}
