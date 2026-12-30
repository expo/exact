@file:Suppress("UNUSED_PARAMETER")

package exact.android

import android.graphics.Matrix
import java.nio.ByteBuffer

internal const val BOX_LISTS = false

internal typealias BoxListEntry = Any
internal typealias RippleMatrices = Any

internal fun BoxListEntry.updateList(buf: ByteBuffer, offset: Int) = false
internal val RippleMatrices.layerMatrix: Matrix get() = error("no box lists")
internal val RippleMatrices.scratchMatrix: Matrix get() = error("no box lists")
internal val RippleMatrices.placement: Matrix get() = error("no box lists")
internal val RippleMatrices.ripplePath: ArrayList<SceneNode> get() = error("no box lists")
internal var RippleMatrices.listedLayer: Boolean
    get() = false
    set(value) {}

internal fun ExactTransforms.list(id: Int): BoxListEntry? = null
internal fun BoxListEntry.sample(row: DoubleArray?) {}
internal val BoxListEntry.hasListSample get() = false
internal val BoxListEntry.visible get() = true
internal fun BoxListEntry.matrix(gt: GestureTransform?, width: Float, height: Float): Matrix? = null
internal fun BoxListEntry.localPoint(gt: GestureTransform?, width: Float, height: Float, u: Float, v: Float): FloatArray? = null
internal fun SceneState.rippleMatrix(
    path: ArrayList<SceneNode>, result: Matrix,
    target: SceneNode, root: Int, density: Float, transformFor: (Int) -> GestureController.TransformState?,
): Matrix? = null
