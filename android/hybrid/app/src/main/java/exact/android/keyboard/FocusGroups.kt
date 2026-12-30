package exact.android

import android.content.Context
import android.view.View
import java.nio.ByteBuffer

internal const val FOCUS_GROUPS = true

internal object FocusNative {
    @JvmStatic external fun order(cells: ByteArray, focused: Int): IntArray
}

abstract class GroupCanvas(context: Context) : PointerCanvas(context) {
    override fun requestChildFocus(child: View, focused: View) {
        super.requestChildFocus(child, focused)
        (this as ExactCanvasView).rememberGroup(focused.tag as? Int ?: 0)
    }
}

private const val GRID = 35
private const val TOOLBAR = 85
private const val ROW = 61
private const val DIALOG = 24
private const val RADIOGROUP = 59
private const val GRIDCELL = 36
private const val COLUMNHEADER = 17
private const val ROWHEADER = 63

private data class Member(val id: Int, val generation: Int)
private fun SceneNode.member() = Member(id, generation)
private val SceneNode.group get() = role == GRID || role == TOOLBAR
private val SceneNode.boundary get() =
    group || role == ROLE_TABLIST || role == ROLE_MENU || role == RADIOGROUP || role == DIALOG

/** The identities and cell bounds must outlive a revision that reuses the scene nodes. */
private class Group(val owner: Member, val controls: List<Member>, val cells: ByteArray, val index: Int)
private class Cell(val row: Int, val id: Int, val left: Float, val right: Float)

internal open class FocusGroups {
    private var previous: Group? = null

    fun remember(canvas: ExactCanvasView, id: Int) {
        previous = groupOf(canvas, id)
    }

    fun recover(canvas: ExactCanvasView) {
        val old = previous ?: return
        val active = old.controls[old.index]
        val scene = canvas.scene
        previous = null
        if (!canvas.hasFocus()) return
        val node = scene.nodes[active.id]
        if (!scene.axTopologyChanged && node?.generation == active.generation && canvas.stops.available(node)) {
            previous = old
            return
        }
        val next = groupOf(canvas, old.owner.id, active)
        if (next == null || next.owner != old.owner) return
        if (next.index >= 0) {
            previous = next
            return
        }
        val available = next.controls.toHashSet()
        for (index in FocusNative.order(old.cells, old.index)) {
            val candidate = old.controls[index]
            if (candidate in available && canvas.stops.focusButton(candidate.id)) return
        }
    }

    private fun groupOf(canvas: ExactCanvasView, id: Int, current: Member? = null): Group? {
        val nodes = canvas.scene.nodes
        val start = nodes[id] ?: return null
        val group = generateSequence(start) { nodes[it.parentId] }.firstOrNull { it.boundary } ?: return null
        if (!group.group) return null
        if (generateSequence(group) { nodes[it.parentId] }.any { it.isAxHidden }) return null
        val controls = ArrayList<Member>()
        val cells = ArrayList<Cell>()
        fun visit(node: SceneNode, x: Float, row: Int, cell: Cell?) {
            if (node.isAxHidden || node !== group && node.boundary) return
            val line = if (node.role == ROW) node.id else row
            val box = when {
                group.role == TOOLBAR -> null
                line != 0 && (node.role == GRIDCELL || node.role == COLUMNHEADER || node.role == ROWHEADER) ->
                    Cell(line, node.id, x, x + node.width)
                else -> cell
            }
            if ((group.role == TOOLBAR || box != null) && canvas.stops.available(node)) {
                controls.add(node.member())
                cells.add(box ?: Cell(0, node.id, 0f, 0f))
            }
            for (child in if (PAINT_ORDER) node.readingChildren else node.children) {
                nodes[child]?.let { visit(it, x + it.x, line, box) }
            }
        }
        visit(group, 0f, 0, null)
        val index = controls.indexOf(current ?: start.member())
        if (index < 0 && current == null) return null
        val data = ByteBuffer.allocate(16 * controls.size)
        for (cell in cells) {
            data.putInt(cell.row).putInt(cell.id).putFloat(cell.left).putFloat(cell.right)
        }
        return Group(group.member(), controls, data.array(), index)
    }
}

internal fun ExactCanvasView.recoverGroup() = stops.recover(this)
internal fun ExactCanvasView.focusGroupButton(id: Int) = stops.focusButton(id)
internal fun ExactCanvasView.rememberGroup(id: Int) = stops.remember(this, id)
