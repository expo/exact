package android.text;

// Record the spacing requested by the host without laying out glyphs on the JVM.
public class StaticLayout {
    private float extra;

    public float getSpacingAdd() {
        return extra;
    }

    public static class Builder {
        private final StaticLayout layout = new StaticLayout();

        public static Builder obtain(CharSequence text, int start, int end, TextPaint paint, int width) {
            return new Builder();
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
