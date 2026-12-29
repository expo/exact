package exact.android

import android.graphics.Matrix
import java.nio.ByteBuffer

internal const val BOX_LISTS = true

/** Only a host built for lists adds a matrix to a transform entry. */
internal open class BoxListEntry {
    var list: BoxAffine? = null
        private set

    fun updateList(buf: ByteBuffer, offset: Int): Boolean {
        if (offset < 0) {
            if (list == null) return false
            list = null
        } else {
            val values = FloatArray(8) { buf.getFloat(offset + 4 * it) }
            if (values.contentEquals(list?.values)) return false
            list = BoxAffine(values)
        }
        return true
    }
}

/** CSS coefficients and the origin relative to the centre, all lengths in dp. */
internal class BoxAffine(val values: FloatArray) {
    private val css = Matrix().apply {
        val v = values
        setValues(floatArrayOf(v[0], v[2], v[4], v[1], v[3], v[5], 0f, 0f, 1f))
    }
    private val forward = Matrix()
    private val inverse = Matrix()
    private val point = FloatArray(2)
    val visible = css.invert(inverse)

    // Translation is applied by the caller, outside the common pivot.
    fun matrix(gt: GestureTransform?, width: Float, height: Float): Matrix {
        val px = width * 0.5f + values[6]
        val py = height * 0.5f + values[7]
        forward.reset()
        forward.preTranslate(px, py)
        if (gt != null) {
            if (gt.rotateDeg != 0f) forward.preRotate(gt.rotateDeg)
            if (gt.scaled) forward.preScale(gt.scale, gt.scaleY)
        }
        forward.preConcat(css)
        forward.preTranslate(-px, -py)
        return forward
    }

    fun localPoint(gt: GestureTransform?, width: Float, height: Float, u: Float, v: Float): FloatArray? {
        if (!visible || !matrix(gt, width, height).invert(inverse)) return null
        point[0] = u - (gt?.tx ?: 0f)
        point[1] = v - (gt?.ty ?: 0f)
        inverse.mapPoints(point)
        return point
    }
}

internal fun ExactTransforms.list(id: Int): BoxAffine? = entryOf(id)?.list

internal open class RippleMatrices {
    protected val layerMatrix = Matrix()
    protected val scratchMatrix = Matrix()
    protected val ripplePath = ArrayList<SceneNode>()
    protected val placement = Matrix()
    protected var listedLayer = false
}

/** Map a ripple or its clip from local dp to canvas dp when the path includes a list. */
internal fun SceneState.rippleMatrix(
    path: ArrayList<SceneNode>, result: Matrix,
    target: SceneNode, root: Int, density: Float, transformFor: (Int) -> GestureController.TransformState?,
): Matrix? {
    var node = target
    var listed = false
    while (path.size < MAX_SCENE_DEPTH) {
        path.add(node)
        if (transforms.list(node.id) != null) listed = true
        if (node.id == root || node.parentId == 0) break
        node = nodes[node.parentId] ?: break
    }
    if (!listed) {
        path.clear()
        return null
    }
    result.reset()
    for (i in path.indices.reversed()) {
        val n = path[i]
        val gt = transformFor(n.id)
        if (n.id != root) {
            result.preTranslate(n.shownX + transforms.dx(n) + (columnOf(n.id)?.colX ?: 0f), n.shownY + transforms.dy(n))
        }
        result.preTranslate(gt?.tx ?: 0f, gt?.ty ?: 0f)
        if (!transforms.preBox(result, n, gt, gt.heightOr(n.shownHeight))) {
            result.preScale(0f, 0f)
            break
        }
        if (n !== target && n.isScrollable) {
            result.preTranslate(-wholePixels(shownScrollX(n), density), -wholePixels(shownScrollY(n), density))
        }
    }
    path.clear()
    return result
}
