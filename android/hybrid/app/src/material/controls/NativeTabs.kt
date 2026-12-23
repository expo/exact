package exact.android

import android.content.pm.ApplicationInfo
import android.content.res.ColorStateList
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.drawable.BitmapDrawable
import android.view.ContextThemeWrapper
import android.view.KeyEvent
import android.view.MenuItem
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityNodeInfo
import android.widget.LinearLayout
import androidx.core.view.ViewCompat
import com.google.android.material.R as Material
import com.google.android.material.bottomnavigation.BottomNavigationView
import com.google.android.material.navigation.NavigationBarView
import kotlin.math.roundToInt

/** The engine selects a root tab bar. Local tab lists and accessories keep their canvas layout. */
internal class NativeTabs(
    private val parent: LinearLayout,
    private val scene: SceneState,
    private val press: NativePress,
) : NativeControl {
    private data class Item(val id: Int, val generation: Int, val mounted: Long)
    private data class Badge(val value: String, val label: String, val background: Int, val color: Int?)
    private data class Face(
        val name: String, val title: String, val icon: String, val ink: Int?, val badge: Badge?,
        val enabled: Boolean, val selected: Boolean, val fill: Int,
    )
    private val symbols = ExactSymbolRenderer()
    private var owner: SceneNode? = null
    private var rowKey: Item? = null
    private var fontScale = 0f
    private var night = 0
    private var rtl = false
    private var items = emptyList<Item>()
    private var faces = emptyList<Face>()
    private var pending: Pair<Int, () -> Unit>? = null
    private val input = TabInput(parent, ::interrupt)
    private val frames = ControlFrame(scene, parent.resources.displayMetrics.density)
    private val slop = ViewConfiguration.get(parent.context).scaledTouchSlop
    private var startX = 0f
    private var startY = 0f
    var view: BottomNavigationView? = null
        private set

    private fun unpack(node: SceneNode): Face? {
        if (node.role != ROLE_TAB) return null
        val children = visible(node) ?: return null
        // The menu icon draws symbols. A bundled picture needs the canvas and its image store.
        val image = children.firstOrNull()
            ?.takeIf { it.kind == KIND_IMAGE && it.imageUrl.startsWith("exact-vec:") } ?: return null
        val caption = children.getOrNull(1)?.takeIf { it.kind == KIND_TEXT }
        val name = node.label.ifBlank { caption?.text.orEmpty() }
        if (name.isBlank()) return null
        val extra = if (caption == null) 1 else 2
        if (children.size > extra + 1) return null
        val badge = children.getOrNull(extra)?.let { box ->
            val value = visible(box)?.singleOrNull()?.takeIf { it.kind == KIND_TEXT } ?: return null
            Badge(value.text, box.label.ifBlank { value.text }, box.bgColor, value.ink)
        }
        val enabled = node.isPressable && !node.isDisabled && !node.isAxHidden &&
            isCanvasTargetLive(scene, node.id, node.generation)
        return Face(name, caption?.text.orEmpty(), image.imageUrl, image.ink, badge,
            enabled, node.isAxSelected, node.bgColor)
    }

    private val SceneNode.ink get() = if (hasTextColor) textColor else null

    /**
     * Children in authored order, without those a style hides. Null when the view could not show one.
     * The parts of a button's caption have empty frames.
     */
    private fun visible(node: SceneNode): List<SceneNode>? =
        node.readingChildren.map { scene.nodes[it] ?: return null }
            .filter { !it.isCovered && it.opacity > 0f }
            .takeIf { it.all(frames::upright) }

    /** Page and window height with the row's part in them: none, over the page or below it. */
    private data class Layout(val page: Float, val window: Int, val row: Int)
    private var last = Layout(0f, 0, 0)
    private var turns = 0

    /**
     * The bar changes the page's height. A row that depends on that height would change back
     * without the bar, and so on. Count its turns until the app or the window changes it.
     */
    private fun settles(row: SceneNode?): Boolean {
        val part = if (row == null) 0 else if (row.flags and FLAG_TAB_SLOT == 0) 1 else 2
        val next = Layout(scene.roots.firstOrNull()?.let(scene.nodes::get)?.height ?: 0f, parent.height, part)
        if (next.window != last.window) turns = 0
        else if (next.row != last.row) turns = if (next.page == last.page) 0 else turns + 1
        last = next
        return turns < 2
    }

    override fun sync() {
        val shown = scene.nodes[scene.tabBar]?.takeIf {
            it.role == ROLE_TABLIST && !it.isAxHidden && frames.of(it) != null
        }
        val nodes = shown?.let(::visible)?.takeIf { it.size in 2..5 }.orEmpty()
        val data = nodes.mapNotNull(::unpack)
        rtl = nodes.isNotEmpty() && nodes.first().x > nodes.last().x
        // Android ignores a view's direction unless the app supports RTL.
        val directed = !rtl || parent.context.applicationInfo.flags and ApplicationInfo.FLAG_SUPPORTS_RTL != 0
        val row = shown?.takeIf { directed && data.size == nodes.size && data.count { it.selected } == 1 }
        if (!settles(row) || row == null) return clear()
        val next = nodes.map { Item(it.id, it.generation, it.mountedAt) }
        val key = Item(row.id, row.generation, row.mountedAt)
        val config = parent.resources.configuration
        if (owner !== row || key != rowKey || next != items || config.fontScale != fontScale ||
            config.uiMode != night) {
            val old = view
            val focus = old?.findFocus()?.id
            val spoken = items.find { old?.findViewById<View>(it.id)?.isAccessibilityFocused == true }
            val same = if (key == rowKey) items.intersect(next.toSet()) else emptySet()
            clear()
            owner = row
            rowKey = key
            fontScale = config.fontScale
            night = config.uiMode
            items = next
            replace(row, true)
            val bar = createBar()
            view = bar
            parent.addView(bar)
            defaults = Palette(bar)
            input.attach(bar)
            update(bar, data, row)
            if (same.any { it.id == focus }) bar.findViewById<View>(focus!!)?.requestFocus()
            if (spoken in same) bar.findViewById<View>(spoken!!.id)?.performAccessibilityAction(
                AccessibilityNodeInfo.ACTION_ACCESSIBILITY_FOCUS, null)
        } else {
            update(checkNotNull(view), data, row)
        }
    }

    /** The canvas may hold a recording and an accessibility tree that contain the row. */
    private fun replace(row: SceneNode, native: Boolean) {
        row.nativeControl = native
        scene.markEnclosingRowDirty(row.id)
        scene.axTopologyChanged = true
    }

    private fun begin(node: SceneNode): () -> Unit {
        // A tab that has another name or is now selected takes a different action.
        fun shown() = faces.getOrNull(items.indexOfFirst { it.id == node.id })?.let { it.name to it.selected }
        val face = shown()
        return press.begin(node) { shown() == face }
    }

    private fun createBar(): BottomNavigationView {
        val themed = ContextThemeWrapper(parent.context, Material.style.Theme_Material3Expressive_DayNight_NoActionBar)
        val bar = BottomNavigationView(themed)
        bar.isSaveEnabled = false
        items.forEachIndexed { i, item -> bar.menu.add(0, item.id, i, "") }
        for (item in items) {
            bar.setItemOnTouchListener(item.id) { v, event -> track(v, item, event) }
            bar.findViewById<View>(item.id).apply {
                setOnLongClickListener {
                    interrupt()
                    true
                }
                setOnKeyListener { _, _, event ->
                    if (event.activates && event.action == KeyEvent.ACTION_DOWN && event.repeatCount == 0) {
                        pending = scene.nodes[item.id]?.let { item.id to begin(it) }
                    }
                    false
                }
            }
        }
        fun select(menu: MenuItem) {
            if (bar !== view || !bar.hasWindowFocus() || !bar.isShown || !menu.isEnabled) return
            val node = scene.nodes[menu.itemId] ?: return
            val held = pending
            if (held != null && held.first != node.id) interrupt()
            val release = pending?.second ?: begin(node)
            pending = null
            release()
        }
        bar.setOnItemSelectedListener {
            select(it)
            false // Commit only when the selected state reaches this window.
        }
        bar.setOnItemReselectedListener(::select)
        return bar
    }

    private class Palette(bar: BottomNavigationView) {
        val indicator = bar.itemActiveIndicatorColor
        val background = bar.backgroundTintList
        val icon = bar.itemIconTintList
        val text = bar.itemTextColor
        var badge: Pair<Int, Int>? = null
    }
    private lateinit var defaults: Palette
    private var reopen = View.NO_ID
    private var surface = 0

    private fun update(bar: BottomNavigationView, next: List<Face>, row: SceneNode) {
        // Let the hidden in-flow row occupy the same space as its replacement.
        val slot = if (row.flags and FLAG_TAB_SLOT != 0) row.height else 0f
        val margin = -(slot * bar.resources.displayMetrics.density).roundToInt()
        val layout = bar.layoutParams as LinearLayout.LayoutParams
        if (layout.topMargin != margin) {
            layout.topMargin = margin
            bar.requestLayout()
        }
        bar.layoutDirection = if (rtl) View.LAYOUT_DIRECTION_RTL else View.LAYOUT_DIRECTION_LTR
        if (bar.contentDescription != row.label) bar.contentDescription = row.label
        if (next == faces && surface == row.bgColor) return
        val selected = next.indexOfFirst { it.selected }
        val old = faces.indexOfFirst { it.selected }
        if (old >= 0 && (old != selected || next.indices.any {
                next[it].name != faces[it].name || next[it].enabled != faces[it].enabled
            })) interrupt()
        val current = next[selected]
        val active = current.ink
        val others = next.filter { !it.selected }
        val idle = (others.find { it.enabled } ?: others.first()).ink
        val colors = if (active != null && idle != null) {
            val disabled = defaults.icon?.getColorForState(intArrayOf(), idle) ?: idle
            ColorStateList(
                arrayOf(intArrayOf(-android.R.attr.state_enabled), intArrayOf(android.R.attr.state_checked), intArrayOf()),
                intArrayOf(disabled, active, idle),
            )
        } else null
        bar.itemIconTintList = colors ?: defaults.icon
        bar.itemTextColor = colors ?: defaults.text
        bar.itemActiveIndicatorColor = current.fill.takeIf { it != 0 }?.let(ColorStateList::valueOf) ?: defaults.indicator
        surface = row.bgColor
        bar.backgroundTintList = surface.takeIf { it != 0 }?.let(ColorStateList::valueOf) ?: defaults.background
        next.forEachIndexed { index, face ->
            val before = faces.getOrNull(index)
            val menu = bar.menu.getItem(index)
            val button = bar.findViewById<View>(menu.itemId)
            if (before?.icon != face.icon) {
                val size = bar.itemIconSize
                val bitmap = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888)
                menu.icon = if (symbols.draw(Canvas(bitmap), face.icon, -1, size.toFloat(), size.toFloat()))
                    BitmapDrawable(bar.resources, bitmap) else null
            }
            menu.isEnabled = face.enabled
            menu.contentDescription = face.name
            menu.tooltipText = face.name
            menu.title = if (face.title.isEmpty() && menu.icon == null) face.name else face.title
            if (before?.badge != face.badge) {
                val badge = face.badge
                if (badge == null) bar.removeBadge(menu.itemId) else {
                    val mark = bar.getOrCreateBadge(menu.itemId)
                    mark.text = badge.value
                    mark.setContentDescriptionForText(badge.label)
                    val original = defaults.badge ?: (mark.backgroundColor to mark.badgeTextColor).also { defaults.badge = it }
                    mark.backgroundColor = badge.background.takeIf { it != 0 } ?: original.first
                    mark.badgeTextColor = badge.color ?: original.second
                }
                if (before != null && before.badge?.label != badge?.label)
                    button.sendAccessibilityEvent(AccessibilityEvent.TYPE_WINDOW_CONTENT_CHANGED)
            }
        }
        if (old >= 0 && reopen != View.NO_ID) {
            ViewCompat.removeAccessibilityAction(bar.findViewById(items[old].id), reopen)
        }
        reopen = if (!current.enabled) View.NO_ID else ViewCompat.addAccessibilityAction(
            bar.findViewById(items[selected].id), "Return to ${current.name}") { v, _ ->
            v.isEnabled && v.isSelected && v.performClick()
        }
        val caption = next.indices.any { !bar.menu.getItem(it).title.isNullOrEmpty() }
        bar.labelVisibilityMode = if (caption) NavigationBarView.LABEL_VISIBILITY_LABELED
            else NavigationBarView.LABEL_VISIBILITY_UNLABELED
        bar.menu.getItem(selected).isChecked = true
        faces = next
    }

    private fun track(button: View, item: Item, event: MotionEvent): Boolean {
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                if (event.buttonState and MotionEvent.BUTTON_PRIMARY.inv() != 0) {
                    interrupt()
                    return true
                }
                startX = event.x
                startY = event.y
                pending = scene.nodes[item.id]?.let { item.id to begin(it) }
            }
            MotionEvent.ACTION_CANCEL -> interrupt()
            else -> {
                fun dragged(x: Float, y: Float) =
                    x < 0 || y < 0 || x >= button.width || y >= button.height ||
                        ExactCanvasView.exceededTouchSlop(x - startX, y - startY, slop.toFloat())
                if (dragged(event.x, event.y) || (0 until event.historySize).any {
                        dragged(event.getHistoricalX(it), event.getHistoricalY(it))
                    }) interrupt()
                if (pending == null || event.actionMasked == MotionEvent.ACTION_UP) {
                    // Finish this gesture before a posted click can pick up another item's press.
                    val end = MotionEvent.obtain(event).apply { action = MotionEvent.ACTION_CANCEL }
                    try { button.onTouchEvent(end) } finally { end.recycle() }
                    if (pending?.first == item.id) button.performClick()
                    return true
                }
            }
        }
        return false
    }

    fun consume(event: KeyEvent) = input.stale(event)
    fun consume(event: MotionEvent) = input.consume(event)

    override fun interrupt() {
        pending?.let { view?.findViewById<View>(it.first)?.isPressed = false }
        pending = null
        view?.cancelPendingInputEvents()
        input.cancel()
    }

    override fun clear() {
        val bar = view ?: return
        interrupt()
        input.attach(null)
        rowKey = null
        view = null
        parent.removeView(bar)
        owner?.let { replace(it, false) }
        owner = null
        items = emptyList()
        faces = emptyList()
    }
}
