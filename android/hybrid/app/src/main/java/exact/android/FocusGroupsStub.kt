@file:Suppress("UNUSED_PARAMETER")

package exact.android

internal const val FOCUS_GROUPS = false
typealias GroupCanvas = PointerCanvas
internal typealias FocusGroups = Any
internal fun ExactCanvasView.recoverGroup() {}
internal fun ExactCanvasView.rememberGroup(id: Int) {}
internal fun ExactCanvasView.focusGroupButton(id: Int) = false
internal fun ExactCanvasView.requestedButton() = 0
internal fun ExactCanvasView.groupScrolled(node: SceneNode) {}
