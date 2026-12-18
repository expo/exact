package exact.android

import android.os.Build
import android.view.accessibility.AccessibilityNodeInfo
import java.nio.ByteBuffer

// Bitmask flags recorded in `SceneState.axStateChanged` for targeted virtual accessibility
// state-change events when accessibility services are active.
const val AX_CHANGE_EXPANDED = 1 shl 0
const val AX_CHANGE_INVALID = 1 shl 1
const val AX_CHANGE_CHECKED = 1 shl 2
const val AX_CHANGE_STATE = 1 shl 3
const val AX_CHANGE_VALUE = 1 shl 4

// Opacity and alpha thresholds used consistently across occlusion and accessibility invalidation (P11).
const val OPAQUE_ALPHA_THRESHOLD = 0xF0
const val OPAQUE_OPACITY_THRESHOLD = 0.99f

// Maximum scene depth supported across Android traversals and ancestor walks,
// matching the Contract parser's 256-level nesting ceiling.
const val MAX_SCENE_DEPTH = 256

const val FIT_FILL = 0
const val FIT_CONTAIN = 1
const val FIT_COVER = 2
const val FIT_NONE = 3
const val FIT_SCALE_DOWN = 4

class ReorderSlotMeta(
    val rowNode: Int,
    val logicalIndex: Int,
    val key: String,
)

class ReorderListMeta(
    val node: Int,
    val listId: String,
    val group: String,
    val totalCount: Int,
    val slots: ArrayList<ReorderSlotMeta> = ArrayList(16),
)

class ReorderHandleMeta(
    val handleNode: Int,
    val rowNode: Int,
    val listNode: Int,
    val disabled: Boolean,
)

data class SceneEntry(
    val visit: Long,
    val nodeId: Int,
    val outlet: Int,
    val colX: Float,
    val colW: Float,
    val order: Int,
    val modalGroup: Int,
    val column: Int,
    val presentation: Int,
    val selected: Boolean,
    val backGuarded: Boolean,
    val isPlaceholder: Boolean,
    val isBackTop: Boolean = false,
    val isBackIncoming: Boolean = false,
)

internal fun accessibilityClassNameOf(node: SceneNode): String = when (node.role) {
    ROLE_BUTTON, ROLE_LINK, ROLE_MENUITEM -> "android.widget.Button"
    ROLE_TEXTBOX, ROLE_SEARCHBOX -> "android.widget.EditText"
    ROLE_CHECKBOX, ROLE_MENUITEM_CHECKBOX -> "android.widget.CheckBox"
    ROLE_SWITCH -> "android.widget.Switch"
    ROLE_RADIO, ROLE_MENUITEM_RADIO -> "android.widget.RadioButton"
    ROLE_SLIDER -> "android.widget.SeekBar"
    ROLE_PROGRESSBAR -> "android.widget.ProgressBar"
    ROLE_COMBOBOX, ROLE_SPINBUTTON -> "android.widget.Spinner"
    ROLE_TAB -> "android.widget.TabWidget"
    ROLE_LIST, ROLE_LISTBOX, ROLE_MENU -> "android.widget.ListView"
    ROLE_IMAGE -> "android.widget.ImageView"
    ROLE_HEADING, ROLE_TEXT -> "android.widget.TextView"
    else -> when {
        node.isEditable -> "android.widget.EditText"
        node.isPressable -> "android.widget.Button"
        node.isScrollable && node.maxScrollX > 0.5f && node.maxScrollY <= 0.5f ->
            "android.widget.HorizontalScrollView"
        node.isScrollable -> "android.widget.ScrollView"
        node.kind == KIND_TEXT -> "android.widget.TextView"
        node.kind == KIND_IMAGE -> "android.widget.ImageView"
        else -> "android.view.ViewGroup"
    }
}

internal fun isCheckableAccessibilityRole(role: Int): Boolean = when (role) {
    ROLE_CHECKBOX,
    ROLE_SWITCH,
    ROLE_RADIO,
    ROLE_MENUITEM_CHECKBOX,
    ROLE_MENUITEM_RADIO,
    -> true
    else -> false
}

internal fun applyAccessibilityNodeRoleAndRange(info: AccessibilityNodeInfo, node: SceneNode) {
    info.className = accessibilityClassNameOf(node)
    info.isHeading = node.role == ROLE_HEADING
    info.isSelected = node.isAxSelected || node.isAxPressed
    val checkable = isCheckableAccessibilityRole(node.role) || node.isAxChecked
    info.isCheckable = checkable
    if (checkable) {
        @Suppress("DEPRECATION")
        info.isChecked = node.isAxChecked
    }
    info.liveRegion = CanvasAccessibility.liveRegionModeOf(node)
    info.isContentInvalid = node.isAxInvalid
    if (Build.VERSION.SDK_INT >= 36) {
        info.expandedState = CanvasAccessibility.expandedStateOf(node)
    }
    if (node.isAxValued) {
        val pct = CanvasAccessibility.rangePercentOf(node)
        info.rangeInfo = if (Build.VERSION.SDK_INT >= 30) {
            AccessibilityNodeInfo.RangeInfo(
                AccessibilityNodeInfo.RangeInfo.RANGE_TYPE_PERCENT,
                0f,
                100f,
                pct,
            )
        } else {
            @Suppress("DEPRECATION")
            AccessibilityNodeInfo.RangeInfo.obtain(
                AccessibilityNodeInfo.RangeInfo.RANGE_TYPE_PERCENT,
                0f,
                100f,
                pct,
            )
        }
    } else if (node.role == ROLE_PROGRESSBAR && Build.VERSION.SDK_INT >= 36) {
        info.rangeInfo = AccessibilityNodeInfo.RangeInfo.INDETERMINATE
    }
}

internal class SavedScroll(
    val gen: Int,
    val x: Float,
    val y: Float,
)

// Only nodes with an authored position need a record. The requested value
// stays independent of the clamped offset and any subsequent user swipe.
internal class ScrollRequest(
    val generation: Int,
    val left: Float?,
    val top: Float?,
    var stamp: Int,
    val across: Boolean,
    previous: ScrollRequest?,
) {
    val writeX = left != null && left != previous?.left
    val writeY = top != null && top != previous?.top
    var reportDue: Boolean = previous != null && previous.across == across && previous.reportDue
}

internal fun SceneState.wroteScroll(id: Int, across: Boolean): Boolean {
    val request = scrollRequests?.get(id) ?: return false
    return request.stamp == applyStamp && (if (across) request.writeX else request.writeY)
}

// A pending owner still needs a report if the new value clamps to the
// same offset. Resample at delivery, just as for owners already queued.
internal fun SceneState.replaceDeferredScroll(id: Int, generation: Int, across: Boolean): Boolean {
    if (!wroteScroll(id, across)) return false
    scrollRequests?.get(id)?.takeIf { it.generation == generation && it.across == across }?.reportDue = true
    return true
}

// A glide owns both axes. Preserve the final report if the app wrote only the other one.
internal inline fun SceneState.interruptScroll(id: Int, across: Boolean, glide: Boolean, stop: (Boolean) -> Unit) {
    if (wroteScroll(id, across) || (glide && wroteScroll(id, !across))) {
        val written = wroteScroll(id, nodes[id]?.reportsScrollX == true)
        if (written) scrollRequests?.get(id)?.reportDue = true
        stop(glide && !written)
    }
}

internal fun SceneState.readScrollRequest(node: SceneNode, geometry: Int, buf: ByteBuffer): ScrollRequest? {
    if (geometry and 12 == 0) {
        scrollRequests?.remove(node.id)
        return null
    }
    val left = if (geometry and 4 != 0) buf.float else null
    val top = if (geometry and 8 != 0) buf.float else null
    check(node.isScrollable && left?.isFinite() != false && top?.isFinite() != false)
    val requests = scrollRequests ?: HashMap<Int, ScrollRequest>().also { scrollRequests = it }
    val previous = requests[node.id]?.takeIf { it.generation == node.generation }
    return ScrollRequest(node.generation, left, top, applyStamp, node.reportsScrollX, previous).also { requests[node.id] = it }
}

internal fun SceneNode.applyScrollBounds(saved: SavedScroll?, request: ScrollRequest?): Boolean {
    if (saved != null && saved.gen == generation) {
        scrollX = saved.x
        scrollY = saved.y
    }
    val beforeX = scrollX
    val beforeY = scrollY
    if (request?.writeX == true) scrollX = checkNotNull(request.left)
    if (request?.writeY == true) scrollY = checkNotNull(request.top)
    scrollX = scrollX.coerceIn(0f, maxScrollX)
    scrollY = scrollY.coerceIn(0f, maxScrollY)
    if (request != null) {
        if (reportsScrollX && request.writeX && scrollX != beforeX) request.reportDue = true
        if (!reportsScrollX && request.writeY && scrollY != beforeY) request.reportDue = true
    }
    return scrollX != beforeX || scrollY != beforeY
}

// A distant write can leave all mounted rows outside the viewport. Queue
// the owner so a reveal in this publication can still change its offset.
internal fun SceneState.queueScrollWrites(
    pending: LinkedHashMap<Int, Pair<Int, Boolean>>?, root: Int,
): LinkedHashMap<Int, Pair<Int, Boolean>>? {
    var reports = pending
    for ((id, request) in scrollRequests ?: return reports) {
        if (!request.reportDue) continue
        val node = nodes[id] ?: continue
        if (!canReplayScroll(node, root)) continue
        request.reportDue = false
        if (reports == null) reports = LinkedHashMap()
        reports[id] = request.generation to node.reportsScrollX
    }
    return reports
}

// Only the canvas that presents the entire chain can settle a scroll.
internal inline fun SceneState.walkScrollChain(start: SceneNode, root: Int, visit: (SceneNode) -> Unit): Boolean {
    var node = start
    var depth = 0
    while (true) {
        if (node.isCovered || node.inert || node.opacity <= 0f || ++depth > nodes.size) return false
        if (node.isDialogRoot && node.id != root) return false
        visit(node)
        if (root != 0 && node.id == root) return true
        if (node.parentId == 0) return root == 0 && node.id in roots
        node = nodes[node.parentId] ?: return false
    }
}

// An immediate send for another owner leaves the quiet drag deferred until it settles.
internal fun MutableMap<Int, Pair<Int, Boolean>>.nextDeferred(
    current: Int, generation: Int, across: Boolean, incoming: Int, defer: Boolean,
): Int {
    remove(incoming)
    if (!defer) return if (current == incoming) 0 else current
    if (current != incoming && current != 0) put(current, generation to across)
    return incoming
}

internal fun SceneState.canReplayScroll(node: SceneNode, root: Int): Boolean =
    node.isScrollable && node.width > 0f && node.height > 0f && walkScrollChain(node, root) {}

internal fun SceneState.takePendingScroll(pending: MutableMap<Int, Pair<Int, Boolean>>, root: Int): SceneNode? {
    val entries = pending.entries.iterator()
    while (entries.hasNext()) {
        val (id, report) = entries.next()
        entries.remove()
        val node = nodes[id] ?: continue
        val (generation, across) = report
        if (node.generation == generation && node.reportsScrollX == across &&
            !ExactCanvasView.isUnboundedQuiet(node.quietLo, node.quietHi) &&
            canReplayScroll(node, root)
        ) return node
    }
    return null
}
