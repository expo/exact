package android.text;

// Record only the requested spacing. This stub does not advance lines or lay out glyphs.
public class StaticLayout {
    private CharSequence text;
    private float extra;

    public CharSequence getText() {
        return text;
    }

    public float getSpacingAdd() {
        return extra;
    }

    public static class Builder {
        private final StaticLayout layout = new StaticLayout();

        public static Builder obtain(CharSequence text, int start, int end, TextPaint paint, int width) {
            Builder builder = new Builder();
            builder.layout.text = text;
            return builder;
        }

        public Builder setAlignment(Layout.Alignment alignment) {
            return this;
        }

        public Builder setIncludePad(boolean includePad) {
            return this;
        }

        public Builder setLineSpacing(float add, float multiplier) {
            if (multiplier != 1f) throw new AssertionError(multiplier);
            layout.extra = add;
            return this;
        }

        public StaticLayout build() {
            return layout;
        }
    }
}
