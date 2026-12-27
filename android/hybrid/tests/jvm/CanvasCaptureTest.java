package exact.android;

import android.content.Context;
import android.content.res.AssetManager;
import exact.android.images.AppFiles;
import exact.android.images.ImageStore;
import java.io.IOException;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.BlockingQueue;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.TimeUnit;
import kotlin.Unit;
import static exact.android.SceneKt.*;

/** Saves the elements inside a canvas of 100 by 50 at twice the size, and reads the files. */
final class CanvasCaptureTest {
    private static final int GREY = 0xFF808080, RED = 0xFFFF0000;
    private static final List<String> GRANTS = List.of("app:/tmp", "app:/data/out");

    private final SceneState scene = new SceneState();
    private final SceneNode ink = box(1, 0, 0, 0, 100, 50, GREY);
    private final SceneNode line = box(2, 1, 10, 20, 80, 2, RED);
    private final BlockingQueue<String> answers = new LinkedBlockingQueue<>();
    private final Path storage;
    private final CanvasCaptures captures;

    private CanvasCaptureTest(Path storage) {
        this.storage = storage;
        var context = new Context();
        context.getResources().getDisplayMetrics().density = 2f;
        ink.setChildren(new int[]{2});
        scene.setRoots(new int[]{1});
        var view = new ExactCanvasView(context, scene, new TextMeasurer(2, null, null),
                new ImageStore(), new ExactVectorRenderer(new AssetManager()), new ExactThemeState(),
                (revision, id, generation) -> Unit.INSTANCE, (id, y) -> Unit.INSTANCE,
                (revision, id, generation, kind, value) -> Unit.INSTANCE, () -> Unit.INSTANCE);
        var main = Thread.currentThread();
        var files = AppFiles.Companion.forApp(storage.resolve("files").toFile(), storage.resolve("cache").toFile());
        captures = new CanvasCaptures(scene, GRANTS, () -> files, node -> view, (revision, node, generation, value) -> {
            answers.add((Thread.currentThread() == main ? "main " : "") + node + " " + generation + " " + value);
            return Unit.INSTANCE;
        });
    }

    private SceneNode box(int id, int parent, float x, float y, float width, float height, int colour) {
        var node = new SceneNode(id);
        node.setParentId(parent);
        node.setGeneration(7);
        node.setX(x);
        node.setY(y);
        node.setWidth(width);
        node.setHeight(height);
        node.setBgColor(colour);
        scene.getNodes().put(id, node);
        return node;
    }

    private record Request(String path, float... clip) {}

    /** Sends the commands of one action as the engine does, and gives their answers. */
    private List<String> run(Request... requests) throws InterruptedException {
        var tail = ByteBuffer.allocate(1024).order(ByteOrder.LITTLE_ENDIAN).putInt(0x45584350).putInt(requests.length);
        for (var request : requests) {
            var path = request.path.getBytes(StandardCharsets.UTF_8);
            tail.putInt(1).putInt(path.length).put(path).put((byte) (request.clip.length > 0 ? 1 : 0));
            for (float side : request.clip) tail.putFloat(side);
        }
        same(true, captures.read(tail.putInt(99).flip()), "tail");
        same(99, tail.getInt(), "the next tail");
        captures.draw();
        var said = new ArrayList<String>();
        for (var request : requests) said.add(answers.poll(30, TimeUnit.SECONDS));
        return said;
    }

    private void refuses(String error, Request request) throws InterruptedException {
        var answer = run(request).get(0);
        var lines = answer.split("\n", 5);
        same("1 7 0 0 " + error + " " + request.path, String.join(" ", lines[0], lines[1], lines[2], lines[4]), error);
        if (lines[3].isEmpty()) throw new AssertionError(error + " needs a sentence");
    }

    private int[] picture(String name) throws IOException {
        var file = ByteBuffer.wrap(Files.readAllBytes(storage.resolve("cache/tmp/" + name)));
        var words = new int[file.remaining() / 4];
        file.asIntBuffer().get(words);
        return words;
    }

    private static void same(Object expected, Object actual, String label) {
        if (!expected.equals(actual)) throw new AssertionError(label + ": expected <" + expected + ">, got <" + actual + ">");
    }

    private void saves() throws Exception {
        var whole = "app:/tmp/a/whole.png";
        var part = "app:/tmp/part.png";
        same(List.of("1 7 200\n100\n\n\n" + whole, "1 7 22\n4\n\n\n" + part),
                run(new Request(whole), new Request(part, 9, 20, 11, 2)), "answers in order");
        var pixels = picture("a/whole.png");
        same(2 + 200 * 100, pixels.length, "size");
        for (int y = 0; y < 100; y++) {
            for (int x = 0; x < 200; x++) {
                boolean red = x >= 20 && x < 180 && y >= 40 && y < 44;
                same(red ? RED : 0, pixels[2 + y * 200 + x], "pixel " + x + "," + y);
            }
        }
        var clipped = picture("part.png");
        same(0, clipped[2 + 1], "left of the line");
        same(RED, clipped[2 + 2], "the line");
        // The next picture replaces the file.
        line.setBgColor(GREY);
        run(new Request(part, 9, 20, 11, 2));
        same(GREY, picture("part.png")[2 + 2], "replaced");
    }

    private void refuses() throws Exception {
        refuses("NotAllowedError", new Request("app:/data/out.png"));
        refuses("NotAllowedError", new Request("app:/data/outside.png"));
        refuses("NotAllowedError", new Request("app:/tmp/../../files/out.png"));
        refuses("IndexSizeError", new Request("app:/tmp/out.png", 90, 0, 20, 10));
        refuses("IndexSizeError", new Request("app:/tmp/out.png", 0, 0, Float.NaN, 10));
        line.setKind(KIND_VIDEO);
        refuses("NotSupportedError", new Request("app:/tmp/out.png"));
        line.setKind(KIND_BOX);
        ink.setHeight(0);
        refuses("InvalidStateError", new Request("app:/tmp/out.png"));
        try (var all = Files.walk(storage)) {
            var names = all.filter(Files::isRegularFile).map(p -> storage.relativize(p).toString()).sorted().toList();
            same(List.of("cache/tmp/a/whole.png", "cache/tmp/part.png"), names, "no other file");
        }
    }

    public static void main(String[] args) throws Exception {
        same(Integer.parseInt(args[0]), CanvasCaptureKt.CAPTURE_EVENT, "the capture event");
        var storage = Files.createTempDirectory("exact-canvas-capture");
        try {
            Files.createDirectories(storage.resolve("cache"));
            var test = new CanvasCaptureTest(storage);
            test.saves();
            test.refuses();
        } finally {
            try (var all = Files.walk(storage)) {
                all.sorted(java.util.Comparator.reverseOrder()).forEach(path -> path.toFile().delete());
            }
        }
        System.out.println("CanvasCaptureTest passed");
    }
}
