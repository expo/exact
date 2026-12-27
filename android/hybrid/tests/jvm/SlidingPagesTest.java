package exact.android;

import android.animation.ValueAnimator;
import android.content.Context;
import android.content.res.AssetManager;
import android.graphics.Canvas;
import android.graphics.RenderNode;
import android.os.SystemClock;
import exact.android.images.ImageStore;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.Arrays;
import java.util.List;
import kotlin.Unit;
import static exact.android.CanvasPredictiveBackKt.*;
import static exact.android.SceneKt.*;
import static exact.android.SceneMetadataKt.ENTRIES_TAIL_MAGIC;

// What the production canvas draws while a page opens or closes without a finger. One dp is one pixel.
final class SlidingPagesTest {
    private static final int RED = 0xffff0000;
    private static final int GREEN = 0xff00ff00;
    private final SceneState scene = new SceneState();
    private final ExactCanvasView canvas;
    private int now = 1000;

    /** A red page (2). A green one (3) opens over it. */
    private SlidingPagesTest() {
        node(1, 0).setChildren(new int[]{2});
        page(2, RED);
        scene.setRoots(new int[]{1});
        var context = new Context();
        context.getResources().getDisplayMetrics().density = 1;
        canvas = new ExactCanvasView(context, scene, new TextMeasurer(1, null, null),
                new ImageStore(), new ExactVectorRenderer(new AssetManager()), new ExactThemeState(),
                (revision, id, generation) -> Unit.INSTANCE, (id, y) -> Unit.INSTANCE,
                (revision, id, generation, kind, value) -> Unit.INSTANCE, () -> Unit.INSTANCE);
        canvas.setSizeForTest(400, 700);
        scene.setBeforeRemovals$main(removed -> {
            keepLeavingPage(canvas, removed);
            return Unit.INSTANCE;
        });
        SystemClock.setUptimeMillisForTest(now);
        change(new int[0], 2);
    }

    private SceneNode node(int id, int parent) {
        var node = new SceneNode(id);
        node.setParentId(parent);
        node.setKind(KIND_BOX);
        node.setWidth(400);
        node.setHeight(700);
        scene.getNodes().put(id, node);
        return node;
    }

    private void page(int id, int color) {
        node(id, 1).setChildren(new int[]{id * 10});
        var card = node(id * 10, id);
        card.setHeight(100);
        card.setBgColor(color);
    }

    /** Show the last of these pages over the others. */
    private void change(int[] removed, int... pages) {
        for (int id : pages) scene.getNodes().get(id).setFlags(id == pages[pages.length - 1] ? 0 : FLAG_COVERED);
        var buf = ByteBuffer.allocate(512).order(ByteOrder.LITTLE_ENDIAN);
        buf.putLong(now).putInt(0).put((byte) 0).putInt(1).putInt(1).putInt(removed.length);
        for (int id : removed) buf.putInt(id);
        buf.putInt(0).putInt(1).putInt(1).put((byte) MASK_CHILDREN).putInt(pages.length);
        for (int id : pages) buf.putInt(id);
        for (int i = 0; i < 4; i++) buf.putInt(0);
        buf.putInt(ENTRIES_TAIL_MAGIC).putInt(pages.length);
        for (int i = 0; i < pages.length; i++) {
            buf.putLong(pages[i]).putInt(pages[i]).putInt(1).putFloat(0).putFloat(0).putInt(i).putInt(0);
            int back = pages.length == 1 ? 0 : i == pages.length - 1 ? 8 : i == pages.length - 2 ? 16 : 0;
            buf.put((byte) 0).put((byte) 0).put((byte) (1 | back)).put((byte) 0);
        }
        scene.applyDelta(Arrays.copyOf(buf.array(), buf.position()));
        canvas.onSceneUpdated();
        onPredictiveBackSceneUpdated(canvas, false);
    }

    private void open() {
        page(3, GREEN);
        change(new int[0], 2, 3);
    }

    private void close() {
        change(new int[]{3, 30}, 2);
    }

    /** What is drawn so many milliseconds later. */
    private Canvas after(int later) {
        now += later;
        SystemClock.setUptimeMillisForTest(now);
        var frame = canvas.frameForTest;
        canvas.frameForTest = null;
        if (frame != null) frame.run();
        var draw = new Canvas();
        canvas.draw(draw);
        return draw;
    }

    private static List<RenderNode> pictures(Canvas canvas, String label) {
        return canvas.drawn.keySet().stream().filter(node -> node.label.equals(label)).toList();
    }

    private static boolean shows(Canvas canvas, int color) {
        return canvas.ops.stream().anyMatch(op -> op.color == color)
            || canvas.drawn.keySet().stream().anyMatch(node -> shows(node.recorded, color));
    }

    /** The opacity of the layer that the page beneath has, or 255 without one. */
    private static int layer(Canvas canvas) {
        return canvas.ops.stream().filter(op -> op.op.equals("saveLayerAlpha")).mapToInt(op -> op.alpha).findFirst().orElse(255);
    }

    private static void same(Object expected, Object actual, String why) {
        if (!expected.equals(actual)) throw new AssertionError(why + ": expected " + expected + ", got " + actual);
    }

    private void rests(int color, String why) {
        var draw = after(300);
        same(List.of(true, false), List.of(shows(draw, color), shows(draw, color == RED ? GREEN : RED)), why);
        same(0, pictures(draw, "pb-exit").size() + pictures(draw, "page-leaving").size(), why + ", with no picture");
        same(true, canvas.frameForTest == null, why + ", and asks for no frame");
    }

    private static void opens() {
        var trial = new SlidingPagesTest();
        trial.open();
        var draw = trial.after(0);
        same(true, shows(draw, RED), "the old page shows first");
        same(0f, pictures(draw, "pb-exit").get(0).alpha, "the new page does not");
        draw = trial.after(60);
        same(true, shows(draw, RED) && layer(draw) > 0 && layer(draw) < 255, "the old page fades out");
        draw = trial.after(140);
        same(false, shows(draw, RED), "the old page is gone");
        same(true, pictures(draw, "pb-exit").get(0).alpha > 0.4f, "the new page fades in");
        trial.rests(GREEN, "the new page is in place");
    }

    private static void closes() {
        var trial = new SlidingPagesTest();
        trial.open();
        trial.rests(GREEN, "open");
        trial.close();
        var draw = trial.after(0);
        var picture = pictures(draw, "page-leaving").get(0);
        same(true, shows(picture.recorded, GREEN), "the picture holds the page");
        same(List.of(1f, 0f), List.of(picture.alpha, picture.x + 0f), "as it was");
        same(false, shows(draw, RED), "the page beneath waits");
        draw = trial.after(60);
        same(picture, pictures(draw, "page-leaving").get(0), "one picture for all frames");
        same(true, picture.alpha < 0.5f && picture.x > 5, "it goes");
        draw = trial.after(140);
        same(0, pictures(draw, "page-leaving").size(), "it is gone");
        same(true, shows(draw, RED) && layer(draw) > 100, "the page beneath fades in");
        trial.rests(RED, "the page beneath is in place");
    }

    private static void turnsRoundOnTheWay() {
        var trial = new SlidingPagesTest();
        trial.open();
        trial.after(100);
        trial.close();
        same(1, pictures(trial.after(0), "page-leaving").size(), "a page that closes while it opens");
        trial.after(100);
        trial.open();
        var draw = trial.after(0);
        same(0, pictures(draw, "page-leaving").size(), "a page that opens while one closes");
        same(1, pictures(draw, "pb-exit").size(), "and slides in");
        trial.rests(GREEN, "after both");
    }

    /** A Back without a swipe: on API 33 and lower it has no start, and a key names no edge. Nothing of the page moves until its change arrives. */
    private static void waitsForTheChange() {
        for (int edge : new int[]{-1, 2}) {
            var trial = new SlidingPagesTest();
            trial.open();
            trial.rests(GREEN, "open");
            if (edge >= 0) onPredictiveBackStarted(trial.canvas, edge, 0, false);
            long token = onPredictiveBackInvoked(trial.canvas);
            same(edge < 0 ? -1L : 3L, lastPredictiveBackExpectedVisit(trial.canvas), "the page that Back closes");
            trial.rests(GREEN, "pressed");
            trial.close();
            onPredictiveBackCommitSettled(trial.canvas, token, false);
            same(1, pictures(trial.after(0), "page-leaving").size(), "Back slides");
            trial.rests(RED, "closed");
        }
    }

    private static void goesAtOnce() {
        var trial = new SlidingPagesTest();
        ValueAnimator.enabled = false;
        trial.open();
        trial.rests(GREEN, "opens with animations off");
        trial.close();
        trial.rests(RED, "closes with animations off");
        ValueAnimator.enabled = true;

        trial = new SlidingPagesTest();
        trial.canvas.setWindowVisibilityForTest(4);
        trial.open();
        trial.close();
        trial.canvas.setWindowVisibilityForTest(0);
        same(false, trial.canvas.getPredictiveBack$main().isActive(), "out of sight");

        // A finger ends the slide, and touches the page where it rests.
        trial = new SlidingPagesTest();
        trial.open();
        trial.after(100);
        cancelPredictiveBackImmediate(trial.canvas, false);
        trial.rests(GREEN, "interrupted");
    }

    static void run() {
        opens();
        closes();
        turnsRoundOnTheWay();
        waitsForTheChange();
        goesAtOnce();
        SystemClock.setUptimeMillisForTest(1000);
    }
}
