package exact.android

import android.content.res.AssetManager
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import android.graphics.Typeface
import android.graphics.text.LineBreaker
import android.text.Layout
import android.text.StaticLayout
import android.text.TextPaint
import android.util.DisplayMetrics
import android.util.TypedValue
import java.io.IOException
import kotlin.math.ceil

/** The ids of the generic families in `contract/lower/src/fonts.rs`. */
private fun family(id: Int) = when (id) {
    3, 4 -> "serif"
    5, 6 -> "monospace"
    else -> "sans-serif"
}

private fun hundreds(weight: Int) = if (weight == 0) 400 else ((weight + 50) / 100 * 100).coerceIn(100, 900)

/** The name of the style and of the clock's layout that have a family and a weight. */
internal fun widgetFace(id: Int, weight: Int) = "${family(id).replace("-", "_")}_${hundreds(weight)}"

/** Measures a text as the `TextView` in `res/layout/exact_widget_text.xml` lays it out. */
internal class WidgetText(private val metrics: DisplayMetrics) {
    /** The size of a text without one, which follows the person's font size. */
    val body = TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, 16f, metrics) / metrics.density

    fun paint(size: Float, weight: Int, family: Int, flags: Int, spacing: Float) = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
        textSize = size * metrics.density
        typeface = Typeface.create(Typeface.create(family(family), Typeface.NORMAL), hundreds(weight), flags and 1 != 0)
        letterSpacing = spacing / size
        if (flags and 2 != 0) fontFeatureSettings = "tnum"
    }

    /** The library calls this. Gives the width, the height and the first baseline. */
    fun measure(
        text: String, size: Float, weight: Int, family: Int, flags: Int, lineHeight: Float, spacing: Float,
        width: Float, lines: Int,
    ): FloatArray {
        val paint = paint(size, weight, family, flags, spacing)
        val room = if (width.isInfinite()) ceil(Layout.getDesiredWidth(text, paint)) else Math.round(width * metrics.density).toFloat()
        val layout = StaticLayout.Builder.obtain(text, 0, text.length, paint, room.toInt())
            .setIncludePad(false)
            .setUseLineSpacingFromFallbacks(true)
            .setBreakStrategy(LineBreaker.BREAK_STRATEGY_SIMPLE)
            .setHyphenationFrequency(Layout.HYPHENATION_FREQUENCY_NONE)
            .build()
        val count = if (lines == 0) layout.lineCount else minOf(lines, layout.lineCount)
        val widest = (0 until count).maxOf { ceil(layout.getLineWidth(it)) }
        val natural = paint.getFontMetricsInt(null) / metrics.density
        val baseline = layout.getLineBaseline(0) / metrics.density
        if (lineHeight > 0) return floatArrayOf(widest / metrics.density, count * lineHeight, baseline + (lineHeight - natural) / 2)
        return floatArrayOf(widest / metrics.density, layout.getLineBottom(count - 1) / metrics.density, baseline)
    }
}

/** A picture of `assets/` in the pixels of its box: the launcher holds the pictures of a widget in memory. */
internal fun widgetPicture(assets: AssetManager, item: WidgetItem, density: Float): Bitmap? {
    val width = Math.round(item.width * density)
    val height = Math.round(item.height * density)
    if (width <= 0 || height <= 0) return null
    val name = "app_${item.picture}"
    val facts = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    val source = try {
        assets.open(name).use { BitmapFactory.decodeStream(it, null, facts) }
        val shrink = minOf(facts.outWidth / width, facts.outHeight / height)
        val options = BitmapFactory.Options().apply { inSampleSize = Integer.highestOneBit(maxOf(1, shrink)) }
        assets.open(name).use { BitmapFactory.decodeStream(it, null, options) }
    } catch (_: IOException) {
        null
    } ?: return null
    val (across, down) = width.toFloat() / source.width to height.toFloat() / source.height
    // The check admits `fill`, which is also the default, `contain` and `cover`.
    val (x, y) = when (item.fit) {
        2 -> minOf(across, down).let { it to it }
        3 -> maxOf(across, down).let { it to it }
        else -> across to down
    }
    val left = (width - source.width * x) / 2
    val top = (height - source.height * y) / 2
    val box = RectF(left, top, left + source.width * x, top + source.height * y)
    return Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888).also {
        Canvas(it).drawBitmap(source, null, box, Paint(Paint.FILTER_BITMAP_FLAG))
    }
}
