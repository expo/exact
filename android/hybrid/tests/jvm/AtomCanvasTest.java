package exact.android;

import android.content.Context;
import android.content.res.AssetManager;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.Rect;
import android.graphics.RectF;
import android.text.Spanned;
import android.view.accessibility.AccessibilityNodeInfo;
import exact.android.images.ImageStore;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Base64;
import java.util.List;
import kotlin.Unit;
import static exact.android.SceneKt.*;

/** Pills on the app's own canvas: a screen reader's actions, one width to measure and draw, and the icon's place. */
public final class AtomCanvasTest {
    private static final int TEXT = 7;
    /** The action of the first pill. */
    private static final int PRESS = 0x02040000;
    private static final String PICTURE = "https://example.com/sam.png";
    private static final String SYMBOL = "exact-vec:0,0,24,24,1:M0,0;L24,24;Z";
    /** The runs of [text], each with the room of its pill or null. */
    private static final String[][] RUNS = {
        {"Ask ", null}, {"Sam Lee", "3 20 2 "}, {" now ", null}, {"tag", "3 0 0 "}, {" ok ", null}, {"new", "3 0 0 "},
    };

    private final SceneState scene = new SceneState();
    private final SceneNode text = new SceneNode(TEXT);
    private final List<String> presses = new ArrayList<>();
    private final ExactCanvasView canvas;

    private AtomCanvasTest() {
        var context = new Context();
        context.getResources().getDisplayMetrics().density = 1f;
        canvas = new ExactCanvasView(context, scene, new TextMeasurer(1, null, null), new ImageStore(),
                new ExactVectorRenderer(new AssetManager()), new ExactThemeState(),
                (revision, id, generation) -> Unit.INSTANCE, (id, y) -> Unit.INSTANCE,
                (revision, id, generation, kind, value) -> {
                    presses.add(id + " " + kind + " " + value);
                    return Unit.INSTANCE;
                },
                () -> Unit.INSTANCE);
        canvas.setSizeForTest(400, 700);
        text.setKind(KIND_TEXT);
        text.setText("Ask Sam Lee now tag ok new");
        text.setWidth(400);
        text.setHeight(20);
        scene.getNodes().put(TEXT, text);
        scene.setRoots(new int[]{TEXT});
        canvas.syncGesturesFromScene$main();
    }

    private static void same(Object expected, Object actual, String label) {
        if (!expected.equals(actual)) throw new AssertionError(label + ": expected <" + expected + ">, got <" + actual + ">");
    }

    private static ByteBuffer bytes(int size) {
        return ByteBuffer.allocate(size).order(ByteOrder.LITTLE_ENDIAN);
    }

    /** Send the runs and the pills as the engine does. The first pill has the icon and the direction. */
    private void pills(String room, int kind, String icon, int direction) {
        var runs = bytes(28 * RUNS.length);
        for (var run : RUNS) runs.putInt(run[0].length()).putFloat(16).putInt(0).putInt(0).putInt(0).putInt(0).putInt(0);
        String rows = "[[4,7,\"" + room + "\"," + kind + ",\"" + icon + "\",\"[Sam Lee](who:1)\",0,-1,null,null,null,0,"
                + direction + ",\"Sam from sales\",[1,4,20]],"
                + "[16,3,\"3 0 0 \",3,\"\",\"[tag](tag:n)\",0,-1,null,null,null,0,0,\"\"],"
                + "[23,3,\"3 0 0 \",3,\"\",\"[new](who:2)\",0,-1,null,null,null,0,0,\"\",[1,30,42]]]";
        byte[] wire = (Base64.getEncoder().encodeToString(runs.array()) + "\n" + rows).getBytes(StandardCharsets.UTF_8);
        var tail = bytes(21 + wire.length).put("ATOM".getBytes(StandardCharsets.UTF_8)).putInt(0).putInt(1);
        TextRunsKt.readAtoms(scene, tail.putInt(TEXT).put((byte) 0).putInt(wire.length).put(wire).flip());
    }

    private List<String> actions() {
        var info = canvas.getAccessibilityNodeProvider().createAccessibilityNodeInfo(TEXT);
        return info.getActionList().stream().filter(action -> action.getLabel() != null)
                .map(action -> action.getId() + " " + action.getLabel()).toList();
    }

    private boolean perform(int action) {
        return canvas.getAccessibilityNodeProvider().performAction(TEXT, action, null);
    }

    private void screenReader(String press) {
        pills("3 20 2 ", 0, PICTURE, 0);
        same(List.of(PRESS + " Sam from sales", PRESS + 2 + " new"), actions(), "the pills that a screen reader can press");
        same(List.of(true, false, true), List.of(perform(PRESS), perform(PRESS + 1), perform(PRESS + 2)), "a press by name");
        same(List.of("7 " + press + " 4 20 0\n[Sam Lee](who:1)", "7 " + press + " 30 42 0\n[new](who:2)"), presses, "the presses");
        same(false, perform(AccessibilityNodeInfo.ACTION_SCROLL_BACKWARD), "a scroll of the screen reader");
        text.setFlags(text.getFlags() | FLAG_DISABLED);
        same(List.of(), actions(), "a disabled text");
        same(false, perform(PRESS), "a press on a disabled text");
        text.setFlags(text.getFlags() & ~FLAG_DISABLED);
        text.setTextFlags(32);
        same(List.of(), actions(), "a text without pointer events");
        same(false, perform(PRESS), "a press on a text without pointer events");
        text.setTextFlags(0);
        same(2, actions().size(), "the text takes presses again");
    }

    /** The stand-in refuses the numbers that Android 10 refuses. */
    private static void reorder() {
        for (int action : List.of(CanvasAccessibility.AX_REORDER_UP, CanvasAccessibility.AX_REORDER_DOWN, CanvasAccessibility.AX_REORDER_LIST_BASE + 1)) {
            new AccessibilityNodeInfo.AccessibilityAction(action, "Move");
        }
    }

    /** The width that the engine gets for the runs. */
    private static float measured() {
        var content = new StringBuilder();
        var runs = bytes(29 * RUNS.length);
        for (var run : RUNS) {
            content.append(run[1] == null ? run[0] : "\uFFFC" + run[1] + run[0]);
            runs.putInt(content.length()).putFloat(16).putShort((short) 400).putShort((short) 0).putShort((short) 0).putFloat(0)
                    .put(new byte[11]);
        }
        var out = new float[3];
        new PlanTextMeasurer(1, null, null).measureRuns(content.toString(), 16, 400, 0, false, 0, 0, false,
                Float.POSITIVE_INFINITY, 0, out, runs.array());
        return out[0];
    }

    private AtomSpan[] laid(float width) {
        AtomsKt.layAtoms(canvas, text, width);
        return ((Spanned) text.getCachedLayout().getText()).getSpans(0, text.getText().length(), AtomSpan.class);
    }

    private void width() {
        pills("3 20 2 ", 0, PICTURE, 0);
        // 13 letters beside the pills, 13 in them, the insets of three pills, and an icon with its gap.
        same(260f + 18 + 22, measured(), "the measured width");
        same(3, laid(measured()).length, "the pills of the drawing");
        same(1, text.getCachedLayout().getLineCount(), "the measured width holds the text");
        same(measured(), text.getCachedLayout().getLineWidth(0), "the drawn width");
    }

    /** Records the box of each icon. */
    private static final class Ink extends Canvas {
        final List<RectF> icons = new ArrayList<>();
        private float x, y, scale = 1;

        @Override
        public void translate(float dx, float dy) {
            x += dx * scale;
            y += dy * scale;
        }

        @Override public void scale(float sx, float sy) { scale *= sx; }

        @Override
        public void drawPath(Path path, Paint paint) { icons.add(new RectF(x, y, x + 24 * scale, y + 24 * scale)); }

        @Override
        public void drawBitmap(Bitmap picture, Rect from, RectF to, Paint paint) { icons.add(to); }
    }

    private void icon() {
        for (int kind : new int[]{0, 2}) {
            for (int direction : new int[]{1, 2}) {
                // An icon of 20 pixels in a line that leaves 14, 6 and no pixels between the insets.
                for (int line : new int[]{40, 20, 12, 5}) {
                    pills("3 20 2 ", kind, kind == 0 ? PICTURE : SYMBOL, direction);
                    var span = laid(line)[0];
                    var ink = new Ink();
                    span.draw(ink, null, 0, 0, 50, 0, 40, 44, new Paint());
                    String label = "kind " + kind + ", direction " + direction + ", line " + line;
                    same(line > 6 ? 1 : 0, ink.icons.size(), "icons, " + label);
                    for (var icon : ink.icons) {
                        boolean inside = icon.left >= 52.99f && icon.right <= 47.01f + line
                                && icon.top >= span.getBox().top && icon.bottom <= span.getBox().bottom;
                        if (!inside) throw new AssertionError("an icon outside its pill, " + label + ": " + icon.left + " to " + icon.right);
                        // The pill is 19 pixels tall. An icon cut to that height leaves half a pixel on each side.
                        float gap = direction == 1 ? icon.left - 53 : 47 + line - icon.right;
                        if (gap > 0.51f) throw new AssertionError("an icon away from its edge, " + label + ": " + gap);
                    }
                }
            }
        }
    }

    private void iconWithoutSize() {
        pills("3 0 2 ", 0, PICTURE, 0);
        same(false, scene.getImageNodesByUrl().containsKey(PICTURE), "a picture without a size is asked for");
        var ink = new Ink();
        laid(400)[0].draw(ink, null, 0, 0, 50, 0, 40, 44, new Paint());
        same(List.of(), ink.icons, "a picture without a size is drawn");
    }

    public static void main(String[] args) {
        new AtomCanvasTest().screenReader(args[0]);
        reorder();
        new AtomCanvasTest().width();
        new AtomCanvasTest().icon();
        new AtomCanvasTest().iconWithoutSize();
    }
}
