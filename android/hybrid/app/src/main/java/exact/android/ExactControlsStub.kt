@file:Suppress("NOTHING_TO_INLINE", "UNUSED_PARAMETER")

package exact.android

import android.widget.FrameLayout

internal const val NATIVE_CONTROLS = false
internal typealias ExactControls = FrameLayout

internal inline fun mountControls(
    page: FrameLayout,
    scene: SceneState,
    canvas: ExactCanvasView,
    dispatch: (Long, Int, Int) -> Unit,
): ExactControls? = null

internal inline fun ExactControls.sync() {}
internal inline fun ExactControls.interrupt() {}
internal inline fun ExactControls.clear() {}
