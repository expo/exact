@file:Suppress("UNUSED_PARAMETER")

package exact.android

import android.graphics.Matrix
import android.graphics.RectF

// SELECTION_EVENTS guards each call.
internal const val SELECTION_EVENTS = false

internal class SelectionReports(canvas: ExactCanvasView) {
    val told: Set<SceneNode> get() = emptySet()
    fun tell(scene: SceneState, node: SceneNode, range: IntRange?, toView: Matrix, clip: RectF, lines: () -> Any?) {}
}
