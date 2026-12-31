package exact.android;

import android.content.res.AssetManager;
import android.graphics.Canvas;
import android.text.TextDirectionHeuristics;
import static exact.android.SceneKt.*;

/** The base direction of a label is its authored `direction`, and without one that of its first letter. */
final class BaseDirectionTest {
    /** Draws [text], and checks whether its layout, or without one the canvas, runs from right to left. */
    private static void draws(String text, int flags, boolean rtl) {
        var draw = new CanvasPrimitives(1, new TextMeasurer(1, null, null),
                new ExactVectorRenderer(new AssetManager()), new ExactThemeState());
        var node = new SceneNode(1);
        node.setText(text);
        node.setFlags(flags);
        draw.drawTextFast(new Canvas(), node, 300, 0, null);
        var lines = node.getCachedLayout();
        var direction = lines == null ? TextDirectionHeuristics.FIRSTSTRONG_LTR : lines.directionForTest;
        if (direction.isRtl(text, 0, text.length()) != rtl) {
            throw new AssertionError("\"" + text + "\" with flags " + flags + " should run "
                    + (rtl ? "right to left" : "left to right"));
        }
    }

    public static void main(String[] args) {
        var today = "\u0627\u0644\u064a\u0648\u0645";
        for (var text : new String[]{"Ada.", "Ada, " + today}) {
            draws(text, FLAG_LAYOUT_RTL, true);
            draws(text, 0, false);
        }
        draws(today + ", Ada", 0, true);
    }
}
