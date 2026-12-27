package exact.android;

import android.content.Context;
import android.graphics.Insets;
import android.view.RoundedCorner;
import android.view.View;
import android.view.WindowInsets;

final class DisplayCornerTest {
    private DisplayCornerTest() {}

    private static final class Window extends CornerInsets {
        final View view = new View(new Context());

        boolean read(WindowInsets insets) { return readCorner(view, insets, 2f); }

        float sent() {
            sendCorner(1, 0);
            return CornerNative.sent;
        }
    }

    /** Radii in pixels, with a negative number for a corner that Android does not report. */
    private static WindowInsets corners(int... radii) {
        WindowInsets insets = new WindowInsets(Insets.of(0, 0, 0, 0));
        for (int i = 0; i < 4; i++) {
            if (radii[i] >= 0) insets.cornersForTest[i] = new RoundedCorner(i, radii[i], 0, 0);
        }
        return insets;
    }

    private static void expect(Object expected, Object actual, String label) {
        if (!expected.equals(actual)) throw new AssertionError(label + ": expected " + expected + ", got " + actual);
    }

    static void run() {
        SdkLevel.at(31, () -> {
            Window window = new Window();
            expect(Float.NaN, window.sent(), "before a reading");
            expect(false, window.read(corners(-1, -1, -1, -1)), "a square display changes nothing");
            expect(true, window.read(corners(96, 100, 60, 60)), "the first radius");
            expect(50f, window.sent(), "the largest radius in dp");
            expect(false, window.read(corners(100, 96, 60, 60)), "the same radius in a turned window");
            expect(true, window.read(corners(-1, -1, 60, 48)), "a window in the lower half");
            expect(30f, window.sent(), "the largest of the corners it has");
            // The insets that reach the page can lack what the window has.
            window.view.rootInsetsForTest = corners(96, 96, 96, 96);
            expect(true, window.read(corners(-1, -1, -1, -1)), "the window's own corners");
            expect(48f, window.sent(), "the radius of the window");
            window.view.rootInsetsForTest = null;
            expect(true, window.read(corners(-1, -1, -1, -1)), "no corner left");
            expect(Float.NaN, window.sent(), "a window away from the corners");
        });
        SdkLevel.at(30, () -> {
            Window window = new Window();
            expect(false, window.read(corners(96, 96, 96, 96)), "Android 11 reports no corner");
            expect(Float.NaN, window.sent(), "Android 11");
        });
        System.out.println("DisplayCornerTest passed");
    }
}
