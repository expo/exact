package exact.android

import android.graphics.Paint
import android.text.SpannableString
import android.text.Spanned
import android.text.TextPaint
import android.text.style.LineHeightSpan
import android.text.style.MetricAffectingSpan

internal const val HINT_SIZE = true

// Android centres the hint and the text independently. Give both layouts the
// editor's vertical metrics while measuring the hint at its own width.
private class HintSize(private val pixels: Float, private val editor: TextPaint) : MetricAffectingSpan(), LineHeightSpan {
    override fun updateDrawState(paint: TextPaint) { paint.textSize = pixels }
    override fun updateMeasureState(paint: TextPaint) { paint.textSize = pixels }

    override fun chooseHeight(
        text: CharSequence, start: Int, end: Int, spanstartv: Int, v: Int, fm: Paint.FontMetricsInt,
    ) {
        editor.getFontMetricsInt(fm)
    }
}

internal fun ExactFieldHost.FieldBinding.syncHintSize(node: SceneNode, density: Float) {
    val size = (node.fieldHints?.traits ?: 0) ushr 25
    // The binding still holds the previous traits until syncTraitsAndPolicy.
    if (hint == node.placeholder && (fieldHints ushr 25) == size) return
    hint = node.placeholder
    view.hint = if (size == 0 || hint.isEmpty()) hint else SpannableString(hint).apply {
        setSpan(HintSize(size * density, view.paint), 0, length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
    }
}
