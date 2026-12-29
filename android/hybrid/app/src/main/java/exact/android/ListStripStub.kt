package exact.android

internal const val LIST_STRIP = false

internal inline val SceneNode.placesAcross: Boolean get() = false

@Suppress("NOTHING_TO_INLINE")
internal inline fun SceneState.shownScrollX(node: SceneNode) = node.scrollX

@Suppress("NOTHING_TO_INLINE", "UNUSED_PARAMETER")
internal inline fun SceneState.placementAxis(id: Int) = ExactCanvasView.SCROLL_AXIS_Y
