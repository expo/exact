@file:Suppress("UNUSED_PARAMETER", "NOTHING_TO_INLINE")
package exact.android

import android.graphics.Bitmap
import java.nio.ByteBuffer

internal const val IMAGE_BLUR = false
typealias ImageBlurHost = BorderHost

internal fun SceneState.removeImageBlur(node: SceneNode) {}
internal fun SceneState.readImageBlur(node: SceneNode, buf: ByteBuffer) {}
internal inline fun SceneState.imageFit(node: SceneNode, density: Float) = node.objectFit
internal inline fun SceneState.shownImage(node: SceneNode, ready: Bitmap?) = ready
internal fun Bitmap.blurred(boxW: Int, boxH: Int, blurredFit: Int) = this
