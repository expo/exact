@file:Suppress("NOTHING_TO_INLINE", "UNUSED_PARAMETER")

package exact.android

import android.graphics.Canvas
import android.view.View
import java.nio.ByteBuffer

internal const val EXACT_PRESS_FEEDBACK_ENABLED: Boolean = false

internal class ExactPressFeedback {
    inline fun clear() {}
    inline fun applyTail(buf: ByteBuffer, whole: Boolean) {}
    inline fun press(view: View, id: Int, inScroller: Boolean): Boolean = false
    inline fun release() {}
    inline fun cancel() {}
    inline fun blocksCache(scene: SceneState, id: Int): Boolean = false
    inline fun transform(canvas: Canvas, id: Int, wPx: Float, hPx: Float) {}
    inline fun opacity(node: SceneNode): Float = node.opacity
    inline fun background(node: SceneNode): Int = node.bgColor
}
