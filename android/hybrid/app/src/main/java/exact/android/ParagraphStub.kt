package exact.android

import android.graphics.Canvas
import android.text.TextPaint
import java.util.TreeMap

internal const val INLINE_PARAGRAPHS = false
internal typealias PlanTextMeasurer = TextMeasurer

internal class InlineStyle(val style: TextPaint)

internal inline fun SceneState.textRuns(
    node: SceneNode, accessible: Boolean, background: Int = 0, visit: (SceneNode, Int) -> Unit,
) {}

internal fun SceneState.paragraphText(node: SceneNode, accessible: Boolean): String = node.text

internal fun CanvasPrimitives.drawParagraph(
    canvas: Canvas?, scene: SceneState, node: SceneNode, width: Float, ink: Int, view: ExactCanvasView? = null,
) {}

internal fun SceneState.runBackgrounds(paragraph: SceneNode): TreeMap<Int, Int>? = null

internal fun SceneState.runInks(paragraph: SceneNode, ink: Int): TreeMap<Int, Int>? = null
