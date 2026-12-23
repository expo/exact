@file:Suppress("NOTHING_TO_INLINE", "UNUSED_PARAMETER")

package exact.android

import android.widget.FrameLayout

internal const val NATIVE_CONTROLS = false
internal typealias ExactControls = FrameLayout
typealias ControlNode = ChildOrder
typealias ControlOwner = PlacementOwner

// Inlining these would leave this file's name in every class that tests NATIVE_CONTROLS.
internal var SceneNode.nativeControl: Boolean
    get() = false
    set(value) {}
internal var SceneState.controls: ExactControls?
    get() = null
    set(value) {}

internal inline fun SceneState.indexControl(node: SceneNode) {}
internal inline fun SceneState.forgetControl(id: Int) {}
internal inline fun SceneState.forgetControls() {}

internal inline fun mountControls(
    page: FrameLayout,
    scene: SceneState,
    canvas: ExactCanvasView,
    dispatch: (Long, Int, Int) -> Unit,
): ExactControls? = null

internal inline fun ExactControls.sync() {}
internal inline fun ExactControls.interrupt() {}
internal inline fun ExactControls.clear() {}
