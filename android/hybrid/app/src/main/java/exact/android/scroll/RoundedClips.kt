package exact.android

import android.graphics.Matrix
import android.graphics.Path
import android.graphics.RectF
import android.graphics.Region
import kotlin.math.roundToInt

internal const val ROUNDED_CLIPS = true

// Keep one scratch buffer with the scene's nodes. Square clips use a plain HashMap.
internal class SceneNodes<K, V>(capacity: Int) : HashMap<K, V>(capacity) {
    val clipRadii = FloatArray(8)
}

private val SceneNode.roundedClip: Boolean
    get() = clipEnabled && (radiusTL > 0f || radiusTR > 0f || radiusBR > 0f || radiusBL > 0f)

private fun FloatArray.outerRadii(n: SceneNode) {
    fill(n.radiusTL, 0, 2)
    fill(n.radiusTR, 2, 4)
    fill(n.radiusBR, 4, 6)
    fill(n.radiusBL, 6, 8)
}

/** The corners of the padding edge, in the scratch buffer of the scene. */
private fun SceneState.clipRadii(n: SceneNode, h: Float) = (nodes as SceneNodes).clipRadii.also {
    it.outerRadii(n)
    insetRadii(it, n.shownWidth, h, n.borderTop, n.borderRight, n.borderBottom, n.borderLeft)
}

internal fun SceneState.outsideRoundedClip(n: SceneNode, x: Float, y: Float, h: Float): Boolean {
    if (!n.roundedClip || n.children.isEmpty()) return false
    val r = clipRadii(n, h)
    val u = x - n.clipX
    val v = y - n.clipY
    if (n.shownClipW <= 0f || n.shownClipH <= 0f || u < 0f || u > n.shownClipW || v < 0f || v > n.shownClipH) return true
    for (i in 0..6 step 2) {
        val dx = if (i == 0 || i == 6) u else n.shownClipW - u
        val dy = if (i < 4) v else n.shownClipH - v
        // A corner with a radius of zero is square.
        if (dx < r[i] && dy < r[i + 1]) {
            val a = 1f - dx / r[i]
            val b = 1f - dy / r[i + 1]
            if (a * a + b * b > 1f) return true
        }
    }
    return false
}

// The transform follows the content. Its clip stays in screen pixels when the content scrolls.
internal class ClipMatrix(parent: Matrix) : Matrix(parent) {
    private var clip: Region? = (parent as? ClipMatrix)?.clip

    private inline fun Region.intersectPath(density: Float, draw: BoxPath.() -> Unit): Region {
        val path = BoxPath().apply(draw)
        path.transform(Matrix(this@ClipMatrix).apply { postScale(density, density) })
        return Region().apply { setPath(path, this@intersectPath) }
    }

    fun clipChildren(
        scene: SceneState, n: SceneNode, h: Float, density: Float,
        left: Int, top: Int, right: Int, bottom: Int,
    ) {
        if (n.children.isEmpty() || !n.isScrollable && !n.clipEnabled) return
        if (!n.roundedClip) {
            val parent = clip ?: return
            clip = parent.intersectPath(density) {
                if (n.isScrollable) addRect(0f, 0f, n.shownWidth, h, Path.Direction.CW)
                else addRect(n.clipX, n.clipY, n.clipX + n.shownClipW, n.clipY + n.shownClipH, Path.Direction.CW)
            }
            return
        }
        clip = (clip ?: Region(left, top, right, bottom)).intersectPath(density) {
            setInnerBox(n.clipX, n.clipY, n.clipX + n.shownClipW, n.clipY + n.shownClipH, scene.clipRadii(n, h))
        }
    }

    fun mapVisible(box: RectF, density: Float) {
        val parent = clip
        if (parent == null) {
            mapRect(box)
            return
        }
        val bounds = if (rectStaysRect()) {
            mapRect(box)
            val l = (box.left * density).roundToInt()
            val t = (box.top * density).roundToInt()
            val r = (box.right * density).roundToInt()
            val b = (box.bottom * density).roundToInt()
            if (parent.quickContains(l, t, r, b)) return
            Region(l, t, r, b).apply { op(parent, Region.Op.INTERSECT) }.bounds
        } else {
            parent.intersectPath(density) { addRect(box, Path.Direction.CW) }.bounds
        }
        box.set(bounds.left / density, bounds.top / density, bounds.right / density, bounds.bottom / density)
    }
}

internal fun Matrix.mapInlineFragment(box: RectF, density: Float) =
    (this as ClipMatrix).mapVisible(box, density)
