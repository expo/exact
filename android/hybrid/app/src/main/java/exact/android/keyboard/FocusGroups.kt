package exact.android

import android.view.KeyEvent
import android.view.View
import exact.android.ExactCanvasView.ScrollStepResult
import java.nio.ByteBuffer

internal const val FOCUS_GROUPS = true

internal object FocusNative {
    @JvmStatic external fun order(cells: ByteArray, focused: Int, key: Int = 0, options: Int = 0): IntArray
}

// On non-fields the policy bit marks an authored key listener. A group uses
// the bare-field bit for aria-orientation="vertical".
private const val LISTENER = FLAG_FIELD_POLICY
private const val VERTICAL = FLAG_FIELD_BARE
private const val GRID = 35
private const val TOOLBAR = 85
private const val ROW = 61
private const val ALERTDIALOG = 8
private const val DIALOG = 24
private const val RADIOGROUP = 59
private const val GRIDCELL = 36
private const val COLUMNHEADER = 17
private const val ROWHEADER = 63

private data class Member(val id: Int, val generation: Int)
private fun SceneNode.member() = Member(id, generation)
private val SceneNode.listens get() = kind != KIND_FIELD && flags and LISTENER != 0
private val SceneNode.group get() = role == GRID || role == TOOLBAR || role == ROLE_TABLIST
private val SceneNode.boundary get() =
    group || role == ROLE_MENU || role == RADIOGROUP || role == DIALOG || role == ALERTDIALOG

/** The identities and cell bounds must outlive a revision that reuses the scene nodes. */
private class Group(
    val owner: Member, val controls: List<Member>, val cells: ByteArray, val index: Int,
    val selected: Member?, val custom: Boolean,
)
private class Cell(val row: Int, val id: Int, val left: Float, val right: Float)

internal open class FocusGroups {
    private class Request(val target: Member, val from: View?)
    private var previous: Group? = null
    private var pending: Request? = null
    private val last = mutableMapOf<Member, Member>()

    fun filterStops(canvas: ExactCanvasView, views: ArrayList<View>, order: List<Int>) {
        val nodes = canvas.scene.nodes
        last.keys.removeAll { nodes[it.id]?.member() != it }
        // A sibling canvas in the window can have the same node ids.
        fun idOf(view: View) = if (view.parent === canvas) view.tag as? Int else null
        val offered = views.mapNotNullTo(HashSet(), ::idOf)
        val skip = HashSet<Int>()
        for (id in order) {
            if (nodes[id]?.group != true) continue
            val group = groupOf(canvas, id, tabEntry = true) ?: continue
            if (group.custom) continue
            val members = group.controls.filter { it.id in offered }
            val current = previous?.takeIf { it.owner == group.owner }
            val entry = current?.let { it.controls[it.index] }?.takeIf { it in members }
                ?: group.selected?.takeIf { it in members }
                ?: last[group.owner]?.takeIf { it in members }
                ?: members.firstOrNull()
            for (member in members) if (member != entry) skip.add(member.id)
        }
        views.removeAll { idOf(it) in skip }
    }

    // The owner captures this default during the press and runs it only if the app allows it.
    var keyDefault: (() -> Unit)? = null
        private set

    fun navigate(canvas: ExactCanvasView, event: KeyEvent): Boolean {
        val group = previous ?: return false
        if (event.action != KeyEvent.ACTION_DOWN || event.isSystem) return false
        val nodes = canvas.scene.nodes
        val source = nodes[group.controls[group.index].id] ?: return false
        val code = event.keyCode
        val control = event.isCtrlPressed
        val options = if (group.custom || event.isAltPressed || event.isMetaPressed || event.isShiftPressed) null
            else nodes[group.owner.id]?.options(code, control)
        if (options == null && source.takesKeys) return false
        if (options != null && source.listens) {
            val member = source.member()
            keyDefault = {
                val active = previous
                if (active != null && active.owner == group.owner && active.controls[active.index] == member &&
                    !active.custom && nodes[group.owner.id]?.options(code, control) == options
                ) move(canvas, active, code, options)
            }
            try {
                return canvas.scene.pressKey(canvas, source, event)
            } finally {
                keyDefault = null
            }
        }
        if (options != null) move(canvas, group, code, options)
        if (KEY_SURFACES) {
            val active = previous ?: return options != null
            val target = nodes[active.controls[active.index].id] ?: return options != null
            if (generateSequence(target) { nodes[it.parentId] }.any { it.listens }) {
                canvas.scene.pressKey(canvas, target, event)
            }
        }
        return options != null
    }

    private fun SceneNode.options(code: Int, control: Boolean): Int? {
        val grid = role == GRID
        val vertical = flags and VERTICAL != 0
        when (code) {
            KeyEvent.KEYCODE_DPAD_LEFT, KeyEvent.KEYCODE_DPAD_RIGHT -> if (control || !grid && vertical) return null
            KeyEvent.KEYCODE_DPAD_UP, KeyEvent.KEYCODE_DPAD_DOWN -> if (control || !grid && !vertical) return null
            KeyEvent.KEYCODE_MOVE_HOME, KeyEvent.KEYCODE_MOVE_END -> if (control && !grid) return null
            else -> return null
        }
        val axis = if (grid) 2 else if (vertical) 1 else 0
        val rtl = if (flags and FLAG_LAYOUT_RTL != 0) 8 else 0
        return axis or rtl or (if (control) 4 else 0)
    }

    private fun move(canvas: ExactCanvasView, group: Group, code: Int, options: Int) {
        val nodes = canvas.scene.nodes
        for (i in FocusNative.order(group.cells, group.index, code, options)) {
            val target = nodes[group.controls[i].id] ?: continue
            canvas.revealButton(target)
            if (focusButton(canvas, target.id)) break
        }
    }

    private fun ExactCanvasView.revealButton(target: SceneNode) {
        var left = 0f
        var node = target
        var moved = false
        while (node.id != renderRootOverride) {
            left += node.x + scene.transforms.dx(node)
            node = scene.nodes[node.parentId] ?: break
            if (!node.canScrollX || node.inert) continue
            val spare = (node.width - target.width).coerceAtLeast(0f)
            val x = node.scrollX.coerceIn(left - spare, left).coerceIn(0f, node.maxScrollX)
            if (x != node.scrollX) {
                applyScrollStep(node, ScrollStepResult(x, node.scrollY), syncOverlays = false)
                moved = true
            }
            left -= scene.shownScrollX(node)
        }
        if (!revealField(FieldFocus(target.id, target.generation)) && moved) onLocalScroll()
        if (NATIVE_CONTROLS && buttons?.faceFor(target) == null) buttons?.sync()
    }

    fun focusButton(canvas: ExactCanvasView, id: Int): Boolean {
        val node = canvas.scene.nodes[id]?.takeIf(canvas.stops::available) ?: return false
        if (!NATIVE_CONTROLS || KEY_SURFACES && node.takesKeys) return canvas.stops.takeButton(id)
        // Material creates a face only for a button in sight. Keep trying the old row otherwise.
        if (id !in canvas.exposedAccessibilityIds()) return false
        pending = null
        canvas.buttons?.faceFor(node)?.let { return it.requestFocus() }

        // Commands arrive before the new button views. Try once when those views match the scene.
        previous = null
        pending = Request(node.member(), canvas.rootView.findFocus())
        return true
    }

    fun requestedButton(canvas: ExactCanvasView): Int {
        val request = pending ?: return 0
        pending = null
        val target = request.target
        if (canvas.rootView.findFocus() !== request.from || canvas.scene.nodes[target.id]?.member() != target) return 0
        return target.id
    }

    fun remember(canvas: ExactCanvasView, id: Int) {
        pending = null
        previous = groupOf(canvas, id)
        previous?.let { last[it.owner] = it.controls[it.index] }
    }

    fun scrolled(canvas: ExactCanvasView, scroller: SceneNode) {
        val old = previous ?: return
        val nodes = canvas.scene.nodes
        if (nodes[old.owner.id]?.role != GRID) return
        // Scrolling the entire grid leaves its columns aligned.
        if (generateSequence(nodes[scroller.parentId]) { nodes[it.parentId] }.none { it.id == old.owner.id }) return
        val next = groupOf(canvas, old.owner.id, old.controls[old.index])
        if (next != null && next.owner == old.owner && next.index >= 0) previous = next
    }

    fun recover(canvas: ExactCanvasView) {
        val old = previous ?: return
        if (!canvas.isAnnouncementSurfaceActive()) return
        val active = old.controls[old.index]
        previous = null
        if (!canvas.hasFocus()) return
        // A modal owns the next key. Do not send it to a neighbour under the modal.
        val node = canvas.scene.nodes[active.id]
        if (node?.generation == active.generation && (node.inert || node.isCovered)) return
        // A sibling can become eligible without changing the accessibility tree.
        val next = groupOf(canvas, old.owner.id, active)
        if (next == null || next.owner != old.owner) return
        if (next.index >= 0) {
            previous = next
            return
        }
        val available = next.controls.toHashSet()
        for (index in FocusNative.order(old.cells, old.index)) {
            val candidate = old.controls[index]
            if (candidate in available && focusButton(canvas, candidate.id)) return
        }
    }

    private fun groupOf(
        canvas: ExactCanvasView, id: Int, current: Member? = null, tabEntry: Boolean = false,
    ): Group? {
        val nodes = canvas.scene.nodes
        val start = nodes[id] ?: return null
        val group = generateSequence(start) { nodes[it.parentId] }.firstOrNull { it.boundary } ?: return null
        if (!group.group) return null
        if (generateSequence(group) { nodes[it.parentId] }.any { it.isAxHidden }) return null
        val controls = ArrayList<Member>()
        val cells = ArrayList<Cell>()
        var selected: Member? = null
        var custom = false
        val place = if (group.role == GRID) FieldPlacement(turns = true) else null
        fun visit(node: SceneNode, row: Int, cell: Cell?) {
            if (node.isAxHidden || node !== group && node.boundary) return
            if (node.listens && !node.isPressable) custom = true
            val line = if (node.role == ROW) node.id else row
            val box = when {
                place == null || node.role == ROW -> null
                cell != null -> cell
                line != 0 && (node.role == GRIDCELL || node.role == COLUMNHEADER || node.role == ROWHEADER) -> {
                    if (!place.resolve(canvas.scene, node, canvas.renderRootOverride, canvas.density, canvas::restingTransform)) return
                    val bounds = place.around(0f, 0f, node.shownWidth, node.shownHeight)
                    Cell(line, node.id, bounds.left, bounds.right)
                }
                else -> null
            }
            val member = group.role == TOOLBAR || box != null || group.role == ROLE_TABLIST && node.role == ROLE_TAB
            if (member && canvas.stops.available(node)) {
                if (selected == null && group.role != TOOLBAR &&
                    (node.isAxSelected || nodes[box?.id]?.isAxSelected == true)) selected = node.member()
                controls.add(node.member())
                if (!tabEntry) cells.add(box ?: Cell(0, node.id, 0f, 0f))
            }
            for (child in if (PAINT_ORDER) node.readingChildren else node.children) {
                nodes[child]?.let { visit(it, line, box) }
            }
        }
        visit(group, 0, null)
        val index = controls.indexOf(current ?: start.member())
        if (tabEntry) return Group(group.member(), controls, ByteArray(0), -1, selected, custom)
        if (index < 0 && current == null) return null
        val data = ByteBuffer.allocate(16 * controls.size)
        for (cell in cells) {
            data.putInt(cell.row).putInt(cell.id).putFloat(cell.left).putFloat(cell.right)
        }
        return Group(group.member(), controls, data.array(), index, selected, custom)
    }
}

internal fun ExactCanvasView.recoverGroup() = stops.recover(this)
internal fun ExactCanvasView.focusGroupButton(id: Int) = stops.focusButton(this, id)
internal fun ExactCanvasView.rememberGroup(id: Int) = stops.remember(this, id)
internal fun ExactCanvasView.requestedButton() = stops.requestedButton(this)
internal fun ExactCanvasView.groupScrolled(node: SceneNode) = stops.scrolled(this, node)
internal fun ExactCanvasView.groupStops(views: ArrayList<View>, order: List<Int>) = stops.filterStops(this, views, order)
internal fun ExactCanvasView.groupKey(event: KeyEvent) = stops.navigate(this, event)
internal fun ExactCanvasView.groupDefault() = stops.keyDefault
