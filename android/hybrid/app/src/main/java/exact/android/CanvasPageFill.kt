package exact.android

import android.graphics.Canvas
import kotlin.math.roundToInt

/**
 * Fills the strip below a page that covered the view and now ends above its bottom edge, in the
 * page's own colour.
 */
internal class CanvasPageFill {
    private var fullPageId = 0
    private var fullPageMount = 0L
    private var fullPageHeight = 0

    fun draw(
        canvas: Canvas, scene: SceneState, gestures: GestureController, page: SceneNode,
        width: Int, height: Int, density: Float,
    ) {
        if (page.kind != KIND_BOX || page.isCovered || page.isDialogRoot ||
            page.opacity < 1f || page.bgColor ushr 24 != 255 ||
            page.shownX != 0f || page.shownY != 0f || (page.shownWidth * density).roundToInt() != width ||
            page.radiusTL > 0f || page.radiusTR > 0f || page.radiusBL > 0f || page.radiusBR > 0f ||
            page.animatingLayout || scene.columnOf(page.id) != null || scene.transforms.hasTransform(page.id) ||
            gestures.transformFor(page.id) != null ||
            (EXACT_GRADIENTS_ENABLED && scene.gradients.hasGradient(page.id))
        ) {
            fullPageId = 0
            return
        }
        val bottom = (page.shownHeight * density).roundToInt()
        if (bottom >= height) {
            fullPageId = page.id
            fullPageMount = page.mountedAt
            fullPageHeight = height
        } else if (bottom > 0 && fullPageId == page.id && fullPageMount == page.mountedAt && fullPageHeight == height) {
            val save = canvas.save()
            canvas.clipRect(0, bottom, width, height)
            canvas.drawColor(page.bgColor)
            canvas.restoreToCount(save)
        }
    }
}
