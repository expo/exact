package exact.android;

import android.content.Context;
import android.content.res.AssetManager;
import android.graphics.Canvas;
import android.graphics.RenderNode;
import exact.android.images.ImageStore;
import java.util.ArrayList;
import java.util.List;
import kotlin.Unit;
import static exact.android.SceneMetadataKt.*;

/** A group is drawn at the same device pixels directly and from its recording. */
public final class PixelGridTest {
    private static final int PAGE = 1, OUTER = 2, GROUP = 3, IMAGE = 4, LABEL = 5, SYMBOL = 6, CLIP = 7, CHILD = 8;
    private static final float SIDE = 24.25f;

    private record Mark(String op, float l, float t, float r, float b) {}

    private static float round(float v) { return (float) Math.floor(v + 0.5f); }

    private static final class Place implements Cloneable {
        float x, y, scale = 1;
        Place copy() { try { return (Place) clone(); } catch (CloneNotSupportedException e) { throw new AssertionError(e); } }
    }

    /** What reaches the screen, in device pixels. */
    private static void flatten(Canvas canvas, Place at, List<Mark> to) {
        var saved = new ArrayList<Place>();
        var nodes = new ArrayList<>(canvas.drawn.entrySet());
        for (int i = 0; i <= canvas.ops.size(); i++) {
            while (!nodes.isEmpty() && nodes.get(0).getValue() == i) {
                RenderNode node = nodes.remove(0).getKey();
                var inner = at.copy();
                inner.x += node.x * at.scale;
                inner.y += node.y * at.scale;
                flatten(node.recorded, inner, to);
            }
            if (i == canvas.ops.size()) return;
            var o = canvas.ops.get(i);
            switch (o.op) {
                case "save", "saveLayer", "saveLayerAlpha" -> saved.add(at.copy());
                case "restore" -> {
                    at = saved.get(o.alpha - 1);
                    while (saved.size() >= o.alpha) saved.remove(saved.size() - 1);
                }
                case "translate" -> { at.x += o.l * at.scale; at.y += o.t * at.scale; }
                case "scale" -> at.scale *= o.l;
                default -> to.add(new Mark(o.op, at.x + o.l * at.scale, at.y + o.t * at.scale, at.x + o.r * at.scale, at.y + o.b * at.scale));
            }
        }
    }

    private static final class Page {
        final SceneState scene = new SceneState();
        final ExactCanvasView view;
        final float density;

        Page(float density, float fraction) {
            this.density = density;
            var context = new Context();
            context.getResources().getDisplayMetrics().density = density;
            view = new ExactCanvasView(context, scene, new TextMeasurer(density, null, null), new ImageStore(),
                new ExactVectorRenderer(new AssetManager()), new ExactThemeState(),
                (revision, id, generation) -> Unit.INSTANCE, (id, y) -> Unit.INSTANCE,
                (revision, id, generation, kind, value) -> Unit.INSTANCE, () -> Unit.INSTANCE);
            view.setSizeForTest(2000, 2000);
            float past = fraction / density;
            // The list is drawn anew in each frame, and the two groups in it have recordings of their own.
            node(PAGE, 0, 0, 0, 700, 700, OUTER).setFlags(SceneKt.FLAG_SCROLLS);
            node(OUTER, PAGE, 16 / density + past, 16 / density + past, 400, 400, GROUP, 9, 10, 11);
            for (int spare = 9; spare < 12; spare++) node(spare, OUTER, 0, 0, 1, 1);
            node(GROUP, OUTER, 8 / density + past, 8 / density + past, 300, 200, IMAGE, LABEL, SYMBOL, CLIP);
            var image = node(IMAGE, GROUP, 4.25f, 6.5f, SIDE, SIDE);
            image.setKind(SceneKt.KIND_IMAGE);
            image.setImageUrl("https://example.com/logo.png");
            var label = node(LABEL, GROUP, 32.75f, 6.5f, 100, 20);
            label.setKind(SceneKt.KIND_TEXT);
            label.setText("Label");
            label.setFontSize(16);
            label.setLineHeight(20);
            var symbol = node(SYMBOL, GROUP, 140.25f, 6.5f, SIDE, SIDE);
            symbol.setKind(SceneKt.KIND_IMAGE);
            symbol.setImageUrl("exact-vec:0,0,24,24,1:M0,0;L24,0;L24,24;Z");
            symbol.setTextFlags(16);
            symbol.setTextColor(0xff000000);
            var clip = node(CLIP, GROUP, 10.25f, 50.5f, 60.25f, 40.25f, CHILD);
            clip.setClipEnabled(true);
            clip.setClipW(60.25f);
            clip.setClipH(40.25f);
            node(CHILD, CLIP, 0, 0, 60.25f, 40.25f).setBgColor(0xff00ff00);
            scene.setRoots(new int[]{PAGE});
        }

        SceneNode node(int id, int parent, float x, float y, float w, float h, int... children) {
            var node = new SceneNode(id);
            node.setParentId(parent);
            node.setX(x);
            node.setY(y);
            node.setWidth(w);
            node.setHeight(h);
            node.setChildren(children);
            scene.getNodes().put(id, node);
            return node;
        }

        List<Mark> draw(boolean cached) {
            var screen = new Canvas() {
                @Override public boolean isHardwareAccelerated() { return cached; }
            };
            view.draw(screen);
            if (cached == screen.drawn.isEmpty()) throw new AssertionError("the page drew " + screen.drawn.size() + " recordings");
            var marks = new ArrayList<Mark>();
            flatten(screen, new Place(), marks);
            return marks;
        }
    }

    private static Mark only(List<Mark> marks, String op) {
        // The list clips before anything in it.
        var found = marks.stream().filter(m -> m.op.equals(op)).toList();
        if (found.size() != (op.equals("clipRect") ? 2 : 1)) throw new AssertionError("the page drew " + marks);
        return found.get(found.size() - 1);
    }

    private static void near(float expected, float actual, String label) {
        if (Math.abs(expected - actual) > 0.01f) throw new AssertionError(label + ": expected " + expected + ", got " + actual);
    }

    private static void same(List<Mark> expected, List<Mark> actual, String label) {
        if (expected.size() != actual.size()) throw new AssertionError(label + ": " + expected + " became " + actual);
        for (int i = 0; i < expected.size(); i++) {
            Mark a = expected.get(i), b = actual.get(i);
            if (!a.op.equals(b.op)) throw new AssertionError(label + ": " + a + " became " + b);
            near(a.l, b.l, label + ", left of " + a.op);
            near(a.t, b.t, label + ", top of " + a.op);
            near(a.r, b.r, label + ", right of " + a.op);
            near(a.b, b.b, label + ", bottom of " + a.op);
        }
    }

    public static void main(String[] args) {
        for (float density : new float[]{1, 2.625f}) {
            for (float fraction : new float[]{0, 0.25f, 0.5f, 0.75f}) {
                String at = fraction + " of a pixel at " + density;
                var page = new Page(density, fraction);
                var direct = page.draw(false);
                for (int i = 0; i < 4; i++) {
                    same(direct, page.draw(true), "recorded at " + at);
                    same(direct, page.draw(false), "direct again at " + at);
                }

                // Every edge is the one nearest to the layout, whatever the groups around it start at.
                float group = 24 + 2 * fraction;
                var image = only(direct, "drawBitmap");
                near(round(group + 4.25f * density), image.l, "the left of the image, " + at);
                near(round(group + 6.5f * density), image.t, "the top of the image, " + at);
                near(round(group + (4.25f + SIDE) * density), image.r, "the right of the image, " + at);
                near(round(group + (6.5f + SIDE) * density), image.b, "the bottom of the image, " + at);
                var child = only(direct, "drawRect");
                near(round(group + 10.25f * density), child.l, "the left of the child, " + at);
                near(round(group + 90.75f * density), child.b, "the bottom of the child, " + at);
                same(List.of(new Mark("clipRect", child.l, child.t, child.r, child.b)), List.of(only(direct, "clipRect")), "the clip of the child, " + at);

                // The platform rounds the baseline once, so the label keeps its place in the layout.
                near(group + 32.75f * density, only(direct, "drawText").l, "the label, " + at);
                // It keeps its size, in the middle of a box that can be a pixel larger or smaller.
                var symbol = only(direct, "drawPath");
                float left = round(group + 140.25f * density), right = round(group + (140.25f + SIDE) * density);
                near((left + right - SIDE * density) / 2, symbol.l, "the symbol, " + at);

                // A recording holds for every place that has the same rest of a pixel, and for no other.
                var scroller = page.scene.getNodes().get(PAGE);
                scroller.setContentHeight(5000);
                scroller.setScrollY(8 / density);
                var recorded = page.scene.getNodes().get(OUTER).getRenderNode().recorded.ops;
                recorded.add(new Canvas.DrawOp("kept", 0, 0, 0, 0, 0, 0, false, false));
                page.draw(true);
                if (!recorded.get(recorded.size() - 1).op.equals("kept")) throw new AssertionError("a scroll recorded the group again, " + at);
                var outer = page.scene.getNodes().get(OUTER);
                outer.setY(outer.getY() + 0.375f / density);
                same(page.draw(false), page.draw(true), "moved by a part of a pixel, " + at);
            }
        }
        System.out.println("PixelGridTest passed");
    }
}
