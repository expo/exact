package exact.android

import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityNodeInfo.AccessibilityAction
import java.nio.ByteBuffer

internal const val ELEMENT_ACTIONS = true

/** Added to a button's id, so that no action has the id of one of Android's own. */
private const val ELEMENT_ACTION_BASE = 1 shl 30

internal class ElementActions {
    var buttons = IntArray(0)

    /** The generation of each button when a screen reader last read its action here. */
    val read = HashMap<Int, Int>()
}

/** The buttons whose presses `aria-actions` or a row with `delete=` offers on other elements (LLP 1114.008). */
open class ElementActionOwner : ContextOwner() {
    internal val elementActions = HashMap<SceneNode, ElementActions>()

    /** The Delete of each row, by the row's scroll. The scene sends no record for it. */
    internal val rowDeletes = HashMap<SceneNode, ElementActions>()
}

internal fun SceneState.readElementActions(node: SceneNode, buf: ByteBuffer) {
    val tag = buf.get(buf.position()).toInt()
    if (tag != 0x23) {
        elementActions.remove(node)
        return
    }
    buf.get()
    val count = buf.int
    check(count in 0..buf.remaining() / 4) { "truncated element actions" }
    elementActions.getOrPut(node, ::ElementActions).buttons = IntArray(count) { buf.int }
}

internal fun SceneState.forgetElementActions(node: SceneNode) {
    elementActions.remove(node)
    rowDeletes.remove(node)
}

/** The actions of an element and the Delete of the row around it, unless the element is that Delete. */
private fun SceneState.actionsOn(owner: SceneNode): List<ElementActions> {
    val found = ArrayList<ElementActions>(2)
    elementActions[owner]?.let(found::add)
    var child = owner
    repeat(MAX_SCENE_DEPTH) {
        val parent = nodes[child.parentId] ?: return found
        if (parent.isSwipeRow) {
            val delete = (if (PAINT_ORDER) parent.readingChildren else parent.children).lastOrNull()
            if (delete != null && child.id != delete) {
                found.add(rowDeletes.getOrPut(parent, ::ElementActions).apply { buttons = intArrayOf(delete) })
            }
            return found
        }
        child = parent
    }
    return found
}

/** The button, while a person can press it in the window with the given root. */
private fun SceneState.offered(id: Int, view: ExactCanvasView): SceneNode? =
    reached(id, view)?.takeIf { !it.isDisabled }

/** The button, while a person can press it or it is only disabled. */
private fun SceneState.reached(id: Int, view: ExactCanvasView): SceneNode? = nodes[id]?.takeIf {
    var drawn = true
    it.isPressable && !it.isPointerNone && it.width > 0f && it.height > 0f &&
        !isEffectivelyAxHidden(id) && walkScrollChain(it, view.renderRootOverride) { node ->
            if (node.hasKeyframes && node.foundOpacity(view.restingTransform(node.id)) <= 0f) drawn = false
        } && drawn
}

internal fun SceneState.offerElementActions(info: AccessibilityNodeInfo, owner: SceneNode, view: ExactCanvasView) {
    for (actions in actionsOn(owner)) for (id in actions.buttons) {
        val button = offered(id, view) ?: continue
        actions.read[id] = button.generation
        info.addAction(AccessibilityAction(ELEMENT_ACTION_BASE or id, actionName(button)))
    }
}

private fun SceneState.actionName(button: SceneNode): String =
    button.label.ifEmpty { StringBuilder().also { descendantText(button, it) }.toString() }

/** Whether a matching action is missing because its button is disabled. */
internal fun SceneState.isActionDisabled(owner: SceneNode, view: ExactCanvasView, matches: (CharSequence) -> Boolean): Boolean =
    actionsOn(owner).any { actions ->
        actions.buttons.any { id ->
            val button = reached(id, view)
            button != null && button.isDisabled && matches(actionName(button))
        }
    }

/** The button that an action of the element presses now. A screen reader can hold an earlier action. */
internal fun SceneState.elementActionButton(owner: SceneNode, action: Int, view: ExactCanvasView): SceneNode? {
    val id = action and ELEMENT_ACTION_BASE.inv()
    val actions = actionsOn(owner).find { action and ELEMENT_ACTION_BASE != 0 && id in it.buttons } ?: return null
    return offered(id, view)?.takeIf { it.generation == actions.read[id] }
}
