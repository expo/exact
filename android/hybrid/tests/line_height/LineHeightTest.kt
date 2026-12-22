package exact.android

import android.app.Activity
import android.app.Instrumentation
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.os.Bundle
import android.text.Layout
import android.text.TextPaint
import android.util.TypedValue
import android.view.View.MeasureSpec
import kotlin.math.ceil
import kotlin.math.roundToInt

class LineHeightTest : Instrumentation() {
    override fun onCreate(arguments: Bundle?) {
        Native.ensureLoaded()
        val plan = context.assets.open("height.plan").use { it.readBytes() }
        val fonts = ExactFontRegistry(context.assets)
        val failures = mutableListOf<String>()
        for (density in listOf(1f, 2f, 2.625f, 2.875f, 3.5f)) {
            for (registry in listOf(fonts, null)) {
                val measurer = TextMeasurer(density, registry)
                val draw = CanvasPrimitives(density, measurer, ExactVectorRenderer(context.assets), ExactThemeState())
                val scene = measure(plan, measurer)
                val nodes = scene.nodes.values.filter { it.kind == KIND_TEXT || it.kind == KIND_FIELD }
                check(nodes.size == 10)
                for (node in nodes) {
                    val paint = measurer.drawPaintFor(node, 0)
                    val gap = paint.fontMetricsInt.leading
                    check((gap > 0) == (registry != null))
                    val frame = (node.height * density).roundToInt()
                    val width = node.width * density
                    val pitch = (node.lineHeight * density).roundToInt()
                    var clipped = false
                    val layout = if (node.kind == KIND_FIELD) {
                        editorLayout(node, paint, density, width.roundToInt(), frame)
                    } else {
                        clipped = drawsBelowFrame(draw, node, width, frame, pitch)
                        checkNotNull(node.cachedLayout)
                    }
                    val correctPitch = (1 until layout.lineCount).all { i ->
                        layout.getLineBaseline(i) - layout.getLineBaseline(i - 1) == pitch
                    }
                    if (!correctPitch || layout.lineCount != 20 || frame < layout.height || clipped) {
                        failures.add("density=$density gap=$gap kind=${node.kind} lineHeight=${node.lineHeight} " +
                            "lines=${layout.lineCount} pitch=$pitch frame=$frame layout=${layout.height} clipped=$clipped")
                    }
                }
            }
        }
        val code = if (failures.isEmpty()) Activity.RESULT_OK else Activity.RESULT_CANCELED
        finish(code, Bundle().apply { putString("result", failures.joinToString("\n").ifEmpty { "passed" }) })
    }

    private fun drawsBelowFrame(
        draw: CanvasPrimitives, node: SceneNode, width: Float, frame: Int, pitch: Int,
    ): Boolean {
        val w = ceil(width).toInt()
        val bitmap = Bitmap.createBitmap(w, frame + pitch, Bitmap.Config.ARGB_8888)
        draw.drawTextFast(Canvas(bitmap), node, width, Color.BLACK)
        val below = IntArray(w * pitch)
        bitmap.getPixels(below, 0, w, 0, frame, w, pitch)
        bitmap.recycle()
        // Antialiasing can shade the adjacent row even when the glyph bounds fit.
        return below.indices.any { Color.alpha(below[it]) >= if (it < w) 128 else 1 }
    }

    private fun measure(plan: ByteArray, measurer: TextMeasurer): SceneState {
        val handle = Native.createWithKept(plan, null, 390f, 5000f, 16f, 0f, 0f, 0f, 0f, measurer)
        check(handle != 0L)
        try {
            return SceneState().apply { applyDelta(checkNotNull(Native.takeDelta(handle))) }
        } finally {
            Native.destroy(handle)
        }
    }

    private fun editorLayout(node: SceneNode, paint: TextPaint, density: Float, width: Int, height: Int): Layout {
        val edit = GrowingEditText(targetContext)
        edit.setSingleLine(false)
        edit.background = null
        edit.setPadding(0, 0, 0, 0)
        edit.setTextSize(TypedValue.COMPLEX_UNIT_PX, paint.textSize)
        edit.typeface = paint.typeface
        edit.setText(node.text)
        syncGrowingField(node, edit, density)
        check(edit.contentSized)
        edit.measure(
            MeasureSpec.makeMeasureSpec(width, MeasureSpec.EXACTLY),
            MeasureSpec.makeMeasureSpec(height, MeasureSpec.EXACTLY),
        )
        edit.layout(0, 0, width, height)
        return checkNotNull(edit.layout)
    }
}
