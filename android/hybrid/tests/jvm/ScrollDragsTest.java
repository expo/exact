package exact.android;

import android.content.Context;
import android.content.res.AssetManager;
import android.view.MotionEvent;
import android.view.VelocityTracker;
import exact.android.images.ImageStore;
import java.nio.ByteBuffer;
import java.util.ArrayList;
import java.util.List;
import kotlin.Unit;
import static android.view.MotionEvent.*;
import static exact.android.SceneKt.*;

// What a scroller of 700 px hears of a finger, in order, on the production canvas at density 2.
final class ScrollDragsTest {
    private static final byte ENDS = 16;

    private final List<String> heard = new ArrayList<>();
    private final SceneNode list = new SceneNode(3);
    private final SceneState scene = new SceneState();
    private final ExactCanvasView canvas;
    private long time;

    private ScrollDragsTest(int flags) {
        var context = new Context();
        context.getResources().getDisplayMetrics().density = 2f;
        var page = new SceneNode(1);
        page.setWidth(200);
        page.setHeight(350);
        page.setChildren(new int[]{3});
        list.setParentId(1);
        list.setKind(KIND_SCROLL);
        list.setFlags(FLAG_SCROLLS | flags);
        list.setWidth(200);
        list.setHeight(350);
        list.setContentHeight(2000);
        list.scrollFlags = ENDS;
        for (var node : List.of(page, list)) scene.getNodes().put(node.getId(), node);
        scene.setRoots(new int[]{1});
        canvas = new ExactCanvasView(context, scene, new TextMeasurer(2, null, null),
                new ImageStore(), new ExactVectorRenderer(new AssetManager()), new ExactThemeState(),
                (revision, id, generation) -> Unit.INSTANCE, (id, y) -> Unit.INSTANCE,
                (revision, id, generation, kind, value) -> {
                    heard.add(switch (kind) {
                        case 40 -> "start";
                        case 64 -> "end " + value;
                        case CanvasTouchMathKt.SCROLL_ENDED -> "rest";
                        default -> throw new AssertionError("kind " + kind);
                    });
                    return Unit.INSTANCE;
                }, () -> Unit.INSTANCE);
        canvas.setSizeForTest(400, 700);
        VelocityTracker.yForTest.clear();
    }

    private void send(int action, int x, int y) {
        var event = MotionEvent.obtain(1L, time += 20, action, x, y, 0);
        event.setPointerIdForTest(7);
        if (!canvas.onTouchEvent(event)) throw new AssertionError("unhandled contact " + action);
        event.recycle();
    }

    // The first 16 px clear the touch slop.
    private void drag(int by) {
        send(ACTION_DOWN, 80, 400);
        send(ACTION_MOVE, 80, 400 - (by < 0 ? -16 : 16) - by);
    }

    private void lift(int y, float velocity) {
        VelocityTracker.yForTest.put(7, velocity);
        send(ACTION_UP, 80, y);
    }

    private void frame() {
        var frame = canvas.frameForTest;
        canvas.frameForTest = null;
        frame.run();
    }

    private void expect(String... expected) {
        if (!heard.equals(List.of(expected))) throw new AssertionError("heard " + heard + ", not " + List.of(expected));
    }

    private void place() {
        scene.getPlacements$main().attach(report -> {
            if (report.getCompleted()) heard.add("rest");
            return Unit.INSTANCE;
        }, node -> Unit.INSTANCE);
        var mounts = ByteBuffer.allocate(20).putInt(0x504c5845).putInt(1).putInt(3).putInt(list.getGeneration()).putInt(0).flip();
        scene.getPlacements$main().read(scene, mounts, new int[0]);
        scene.getPlacements$main().commit(scene);
    }

    private static ScrollDragsTest listening() {
        return new ScrollDragsTest(FLAG_SCROLL_DRAGS);
    }

    static void run() {
        var held = listening();
        held.send(ACTION_DOWN, 80, 400);
        held.send(ACTION_MOVE, 80, 395);
        held.expect();
        held.send(ACTION_MOVE, 80, 344);
        held.send(ACTION_MOVE, 80, 344);
        held.expect("start");
        held.lift(344, 0);
        held.expect("start", "end 0,0.0,0.0,20.0,0", "rest");

        for (boolean placed : List.of(false, true)) {
            var thrown = listening();
            if (placed) thrown.place();
            thrown.drag(40);
            thrown.lift(344, -800);
            // The stub's fling covers a quarter of the velocity: 200 px, or 100 points past 20.
            thrown.expect("start", "end 0,0.4,0.0,120.0,1");
            thrown.frame();
            thrown.expect("start", "end 0,0.4,0.0,120.0,1", "rest");

            var cancelled = listening();
            if (placed) cancelled.place();
            cancelled.drag(40);
            cancelled.send(ACTION_CANCEL, 80, 344);
            cancelled.expect("start", "end 0,0.0,0.0,20.0,0", "rest");
        }

        var caught = listening();
        caught.drag(40);
        caught.lift(344, -800);
        caught.heard.clear();
        caught.drag(40);
        caught.lift(344, 0);
        // The stub's stopped fling takes its last offset.
        caught.expect("start", "end 0,0.0,0.0,40.0,0", "rest");

        var edge = listening();
        edge.drag(-40);
        edge.lift(456, 800);
        edge.expect("start", "end 0,-0.4,0.0,0.0,0");

        var across = listening();
        across.list.setContentHeight(350);
        across.list.setContentWidth(900);
        across.list.scrollFlags = ENDS | 2;
        across.send(ACTION_DOWN, 300, 80);
        across.send(ACTION_MOVE, 244, 80);
        across.send(ACTION_UP, 244, 80);
        across.expect("start", "end 0.0,0,20.0,0.0,0", "rest");

        var left = listening();
        left.drag(40);
        left.canvas.detachForTest();
        left.expect("start", "end 0,0.0,0.0,20.0,0");

        var gone = listening();
        gone.drag(40);
        gone.scene.getNodes().remove(3);
        gone.canvas.onSceneUpdated();
        gone.lift(344, 0);
        gone.expect("start");

        var plain = new ScrollDragsTest(0);
        plain.drag(40);
        plain.lift(344, 0);
        plain.expect("rest");
        VelocityTracker.yForTest.clear();
        System.out.println("ScrollDragsTest passed");
    }
}
