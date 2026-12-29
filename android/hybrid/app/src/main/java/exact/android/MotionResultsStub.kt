@file:Suppress("UNUSED_PARAMETER")

package exact.android

import java.nio.ByteBuffer

/** No action awaits a motion. */
internal const val MOTION_RESULTS = false
internal typealias MotionResultsOwner = ShortcutOwner

internal typealias MotionResults = Unit
internal fun MotionResults(scene: SceneState, page: ExactCanvasView, sheet: (SceneNode) -> ExactCanvasView?) {}
internal fun MotionResults.settle() {}
internal fun MotionResults.reset() {}
internal fun MotionResults.schedule(canvas: ExactCanvasView) {}
internal fun MotionResults.detach(canvas: ExactCanvasView) {}

internal inline var SceneState.motionResults: MotionResults?
    get() = null
    set(value) {}

internal inline fun SceneState.readAwaited(buf: ByteBuffer) {}
