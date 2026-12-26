package android.view;

import android.graphics.Insets;

/** The insets of a window with only the software keyboard, or only a status bar. */
public final class WindowInsets {
    private final Insets insets;

    public WindowInsets(Insets insets) { this.insets = insets; }

    public Insets getInsets(int types) { return insets; }

    public static final class Type {
        public static int systemBars() { return 7; }
        public static int ime() { return 8; }
        public static int displayCutout() { return 128; }
    }
}
