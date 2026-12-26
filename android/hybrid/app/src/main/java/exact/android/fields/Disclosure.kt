package exact.android

import android.view.View
import android.view.ViewGroup
import android.view.accessibility.AccessibilityNodeInfo
import android.view.inputmethod.InputMethodManager

internal const val DISCLOSURES = true

/** An editor in a closed section. Its view stays in the window, because a new one has no undo. */
internal class ClosedEditor(val binding: ExactFieldHost.FieldBinding) {
    val start = binding.view.selectionStart
    val end = binding.view.selectionEnd
}

internal open class DisclosureHost {
    val closed = HashMap<Int, ClosedEditor>()
}

/**
 * The control that opens the closed section around a node: it is collapsed and stands right before
 * the hidden content. Of sections inside each other, only the outermost still shows its control.
 */
internal fun SceneState.openerOf(id: Int): SceneNode? {
    var opener: SceneNode? = null
    var node = nodes[id]
    var steps = nodes.size
    while (node != null && steps-- > 0) {
        val parent = nodes[node.parentId]
        if (node.isCovered && parent != null) {
            val before = parent.children.getOrNull(parent.children.indexOf(node.id) - 1)
            nodes[before]?.takeIf { it.isAxCollapsed }?.let { opener = it }
        }
        node = parent
    }
    return opener
}

/** Drop the editors that no closed section holds any more, or all of them. */
internal fun ExactFieldHost.dropClosed(all: Boolean = false) {
    // A page that comes back must not open the keyboard for a field that its section hides.
    savedFocusByScope.values.removeIf { scene.openerOf(it.nodeId) != null }
    closed.entries.removeIf { (id, editor) ->
        val binding = editor.binding
        val kept = !all && scene.nodes[id]?.generation == binding.generation
        if (!kept) {
            binding.view.binding = null
            binding.view.onCompositionChanged = null
            (binding.view.parent as? ViewGroup)?.removeView(binding.view)
        }
        !kept
    }
}

/** Put away the editors whose section closed. The focus goes to the control that opens it again. */
internal fun ExactFieldHost.closeEditors(live: Set<Int>, canvas: ExactCanvasView?) {
    for ((id, binding) in bindings.filterKeys { it !in live }) {
        val opener = scene.openerOf(id) ?: continue
        if (scene.nodes[id]?.generation != binding.generation) continue
        val edit = binding.view
        val editor = ClosedEditor(binding)
        edit.pendingWindowFocus = null
        if (edit.isAccessibilityFocused) {
            canvas?.accessibilityNodeProvider
                ?.performAction(opener.id, AccessibilityNodeInfo.ACTION_ACCESSIBILITY_FOCUS, null)
        }
        if (edit.isFocused) {
            edit.context.getSystemService(InputMethodManager::class.java)
                ?.hideSoftInputFromWindow(edit.windowToken, 0)
            // The editor hears the focus leave, so its edit ends as in any other field. The canvas
            // stands for a control without a view of its own for the keyboard.
            if (canvas?.findViewWithTag<View>(opener.id)?.requestFocus() != true) canvas?.requestFocus()
        }
        // The text of a password does not outlive its field.
        if (binding.isSecure) continue
        edit.visibility = View.GONE
        closed[id] = editor
        bindings.remove(id)
    }
}

/** Bring back the editor of a section that opened again, with its selection and undo. */
internal fun ExactFieldHost.reopen(id: Int) {
    val editor = closed.remove(id) ?: return
    val edit = editor.binding.view
    bindings[id] = editor.binding
    edit.visibility = View.VISIBLE
    edit.restoreSelection(editor.start, editor.end)
}
