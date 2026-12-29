@file:Suppress("UNUSED_PARAMETER")

package exact.android

import android.graphics.Matrix
import java.nio.ByteBuffer

internal const val BOX_LISTS = false

internal open class BoxListEntry {
    fun updateList(buf: ByteBuffer, offset: Int) = false
}

internal fun ExactTransforms.list(id: Int): BoxListEntry? = null
internal val BoxListEntry.visible get() = true
internal fun BoxListEntry.matrix(gt: GestureTransform?, width: Float, height: Float): Matrix? = null
internal fun BoxListEntry.localPoint(gt: GestureTransform?, width: Float, height: Float, u: Float, v: Float): FloatArray? = null
internal fun SceneState.rippleMatrix(
    target: SceneNode, root: Int, density: Float, transformFor: (Int) -> GestureController.TransformState?,
): Matrix? = null
