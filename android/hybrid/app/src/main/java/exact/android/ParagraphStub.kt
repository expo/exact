package exact.android

import android.graphics.Canvas

internal const val INLINE_PARAGRAPHS = false
internal typealias PlanTextMeasurer = TextMeasurer

internal fun SceneState.paragraphText(node: SceneNode): String = node.text

internal fun CanvasPrimitives.drawParagraph(canvas: Canvas, scene: SceneState, node: SceneNode, width: Float, ink: Int) {}

internal fun SceneState.inlineHit(node: SceneNode, x: Float, y: Float, accessible: Boolean): Pair<SceneNode, android.graphics.RectF>? = null

internal fun ExactCanvasView.inlineBounds(
    scene: SceneState, node: SceneNode, matrix: android.graphics.Matrix, clip: android.graphics.Rect,
): Map<Int, android.graphics.Rect> = emptyMap()
