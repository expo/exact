package exact.android;

import android.content.Context;
import static android.view.MotionEvent.*;
import static exact.android.SceneKt.*;

/** What a press and a screen reader find inside a panel in a layout transition. */
final class MovingPanelTest {
    private final CanvasHandoffTest test;
    private final SceneState scene;
    private final ExactCanvasView canvas;

    MovingPanelTest(CanvasHandoffTest test) {
        this.test = test;
        scene = test.scene;
        canvas = test.canvas;
    }

    // The ripple draws on a layer of its own, at the place of the press.
    void rippleWhileItsPanelMoves() {
        try {
            var field = ExactCanvasView.class.getDeclaredField("ripple");
            field.setAccessible(true);
            var ripple = (PressRipple) field.get(canvas);
            var panel = scene.getNodes().get(1);
            test.owner(ACTION_DOWN, 300);
            panel.setLayoutSample$main(new double[]{0, 0, 400, 800});
            canvas.layoutFrame$main();
            test.expect(ripple.getTargetId() == 3, "a panel that grows below its button dropped the ripple");
            panel.setLayoutSample$main(new double[]{0, 20, 400, 800});
            canvas.layoutFrame$main();
            test.expect(ripple.getTargetId() == 0, "the ripple stayed where the button was");
        } catch (ReflectiveOperationException e) {
            throw new AssertionError(e);
        }
    }

    void boundsInsideAMovingPanel() {
        var panel = scene.getNodes().get(1);
        panel.setBorderRight(1);
        panel.setBorderBottom(1);
        panel.setClipEnabled(true);
        panel.setClipW(399);
        panel.setClipH(699);
        var button = new SceneNode(4);
        button.setKind(KIND_BOX);
        button.setParentId(1);
        button.setFlags(FLAG_PRESSABLE);
        button.setLabel("Close");
        button.setX(10);
        button.setY(40);
        button.setWidth(200);
        button.setHeight(40);
        panel.setChildren(new int[]{4});
        scene.getNodes().put(4, button);
        panel.setLayoutSample$main(new double[]{0, 0, 120, 62});
        canvas.layoutFrame$main();
        var bounds = new android.graphics.Rect();
        canvas.getAccessibilityNodeProvider().createAccessibilityNodeInfo(4).getBoundsInScreen(bounds);
        test.expect(bounds.equals(new android.graphics.Rect(10, 40, 119, 61)), "bounds inside a moving panel " + bounds);
    }

    static void rippleHostReportsItsFrames() {
        for (boolean hardware : new boolean[]{true, false}) {
            var view = new android.view.View(new Context());
            view.hardwareForTest = hardware;
            int[] queued = {0};
            new ViewRippleHost(view).invalidate(() -> queued[0]++);
            if (queued[0] != (hardware ? 0 : 1)) throw new AssertionError("only a software frame is taken as queued");
            view.getViewTreeObserver().dispatchFrameCommitForTest();
            if (queued[0] != 1) throw new AssertionError("a frame reports once that it is queued: " + queued[0]);
        }
    }
}
