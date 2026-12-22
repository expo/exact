package android.text;

import android.graphics.Paint;

public class TextPaint extends Paint {
    public FontMetricsInt getFontMetricsInt() {
        FontMetricsInt metrics = new FontMetricsInt();
        getFontMetricsInt(metrics);
        return metrics;
    }

    public int getFontMetricsInt(FontMetricsInt metrics) {
        throw new UnsupportedOperationException();
    }
}
