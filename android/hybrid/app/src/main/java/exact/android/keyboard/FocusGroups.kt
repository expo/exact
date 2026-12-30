package exact.android

import android.view.KeyEvent
import android.view.View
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

    fun navigate(canvas: ExactCanvasView, event: KeyEvent): Boolean {
        val group = previous ?: return false
        if (event.action != KeyEvent.ACTION_DOWN || event.isAltPressed || event.isMetaPressed || event.isShiftPressed) return false
        val code = event.keyCode
        if (code !in KeyEvent.KEYCODE_DPAD_UP..KeyEvent.KEYCODE_DPAD_RIGHT &&
            code != KeyEvent.KEYCODE_MOVE_HOME && code != KeyEvent.KEYCODE_MOVE_END) return false
        val nodes = canvas.scene.nodes
        val owner = nodes[group.owner.id] ?: return false
        if (event.isCtrlPressed && (owner.role != GRID || code !in KeyEvent.KEYCODE_MOVE_HOME..KeyEvent.KEYCODE_MOVE_END)) return false
        if (group.custom && !KEY_SURFACES) return false
        if (!group.custom) {
            val axis = when {
                owner.role == GRID -> 2
                owner.flags and VERTICAL != 0 -> 1
                else -> 0
            }
            val control = if (event.isCtrlPressed) 4 else 0
            val rtl = if (owner.flags and FLAG_LAYOUT_RTL != 0) 8 else 0
            for (i in FocusNative.order(group.cells, group.index, code, axis or control or rtl)) {
                val target = nodes[group.controls[i].id] ?: continue
                if (NATIVE_CONTROLS && canvas.buttons?.faceFor(target) == null) continue
                if (focusButton(canvas, target.id)) break
            }
        }
        // A surrounding action sees the new target, even when the key stayed at an edge.
        if (KEY_SURFACES) {
            val active = previous ?: return true
            val target = nodes[active.controls[active.index].id] ?: return true
            if (generateSequence(target) { nodes[it.parentId] }.any { it.flags and LISTENER != 0 }) {
                canvas.scene.pressKey(canvas, target, event)
            } else if (group.custom) return false
        }
        return true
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
            if (node.kind != KIND_FIELD && node.flags and LISTENER != 0) custom = true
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
