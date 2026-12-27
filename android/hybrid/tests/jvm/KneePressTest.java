package exact.android;

import java.util.List;
import static android.view.MotionEvent.*;

/** When the canvas ends the press under a swipe. The recognizer's answers are scripted. */
final class KneePressTest {
    private static final int BEGAN = 1, CHANGED = 2, ENDED = 3, WAITS = 8;
    private static final String KNEE = "swipe(both, knee=40, cancel-press=knee)";

    /** Presses the button inside a swipe, moves by each `{dx, dy, answer}`, lifts, and counts the presses. */
    private static void check(String why, int presses, String spec, int[]... moves) {
        var touch = new CanvasHandoffTest(false);
        var node = touch.scene.getNodes().get(1);
        node.setGestureSpec(spec);
        touch.registerSheet(true);
        Native.steps.clear();
        Native.steps.add(0);
        for (var move : moves) Native.steps.add(move[2]);
        touch.sendAt(ACTION_DOWN, 7, 80, 300, -1, 0, 0, 0);
        for (int i = 0; i < moves.length; i++) {
            int action = i == moves.length - 1 ? ACTION_UP : ACTION_MOVE;
            touch.sendAt(action, 7, 80 + moves[i][0], 300 + moves[i][1], -1, 0, 0, 0);
        }
        touch.expect(touch.presses.size() == presses, why + ": " + touch.presses.size() + " presses");
        // The next contact starts afresh.
        touch.presses.clear();
        Native.steps.clear();
        touch.owner(ACTION_DOWN, 300);
        touch.owner(ACTION_UP, 300);
        touch.expect(touch.presses.size() == 1, why + ": lost the next tap");
    }

    static void run() {
        check("short of the knee", 1, KNEE,
                new int[]{20, 0, BEGAN | WAITS}, new int[]{50, 0, CHANGED | WAITS}, new int[]{50, 0, ENDED | WAITS});
        check("past the knee and back", 0, KNEE,
                new int[]{20, 0, BEGAN | WAITS}, new int[]{70, 0, CHANGED},
                new int[]{30, 0, CHANGED}, new int[]{30, 0, ENDED});
        check("past the knee with the release", 0, KNEE,
                new int[]{20, 0, BEGAN | WAITS}, new int[]{70, 0, ENDED});
        // The canvas measures its slop around the finger, and the swipe only along its axis.
        check("a slanted start", 1, KNEE,
                new int[]{15, 7, 0}, new int[]{20, 9, BEGAN | WAITS}, new int[]{20, 9, ENDED | WAITS});
        check("a slanted finger without a swipe", 0, KNEE, new int[]{15, 7, 0}, new int[]{15, 7, 0});
        check("a finger that turns down the page", 0, KNEE,
                new int[]{15, 7, 0}, new int[]{15, -40, 0}, new int[]{0, 0, 0});
        check("off the button", 0, KNEE,
                new int[]{20, 0, BEGAN | WAITS}, new int[]{20, 500, ENDED | WAITS});
        check("a swipe without the option", 0, "swipe(both, knee=40)",
                new int[]{20, 0, BEGAN}, new int[]{20, 0, ENDED});

        var touch = new CanvasHandoffTest(false);
        touch.scene.getNodes().get(1).setGestureSpec(KNEE);
        touch.registerSheet(true);
        Native.steps.clear();
        Native.steps.addAll(List.of(0, BEGAN | WAITS, CHANGED | WAITS, CHANGED | WAITS, ENDED | WAITS));
        touch.sendAt(ACTION_DOWN, 7, 80, 300, -1, 0, 0, 0);
        touch.sendAt(ACTION_MOVE, 7, 100, 300, -1, 0, 0, 0);
        touch.sendAt(ACTION_POINTER_DOWN | (1 << 8), 7, 100, 300, 9, 200, 300, 0);
        touch.sendAt(ACTION_POINTER_UP | (1 << 8), 7, 100, 300, 9, 200, 300, 0);
        touch.sendAt(ACTION_UP, 7, 100, 300, -1, 0, 0, 0);
        touch.expect(touch.presses.isEmpty(), "a second finger ends the press");
        Native.steps.clear();
    }
}
