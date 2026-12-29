package exact.android;

import android.content.Context;
import android.view.View;
import exact.android.images.ImageStore;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.concurrent.CountDownLatch;
import kotlin.Triple;
import kotlin.Unit;
import kotlin.jvm.functions.Function0;

/** The engine reads the corner of each layer from the corner of the page. */
final class LayerPlacesTest {
    private LayerPlacesTest() {}

    private static View at(int x, int y, int width) {
        View view = new View(new Context());
        view.setScreenLocForTest(x, y);
        view.layout(0, 0, width, 40);
        return view;
    }

    static void run() {
        List<Triple<Integer, Integer, View>> layers =
                List.of(new Triple<>(7, 2, at(30, 260, 200)), new Triple<>(8, 1, at(0, 0, 0)), new Triple<>(9, 3, at(5, 60, 80)));
        ByteBuffer rows = ByteBuffer.wrap(LayerPlacesKt.placeRows(at(10, 60, 400), 2f, layers)).order(ByteOrder.LITTLE_ENDIAN);
        for (float expected : new float[]{7, 2, 10f, 100f, 9, 3, -2.5f, 0f}) {
            boolean number = rows.position() % 16 < 8;
            float found = number ? rows.getInt() : rows.getFloat();
            if (found != expected) throw new AssertionError(found + " for " + expected);
        }
        // The layer without a size has no row.
        if (rows.hasRemaining()) throw new AssertionError("rows left: " + rows.remaining());
        try {
            reports();
        } catch (ReflectiveOperationException | InterruptedException e) {
            throw new AssertionError(e);
        }
        System.out.println("LayerPlacesTest passed");
    }

    private static ExactCanvasView canvas() {
        ExactCanvasView canvas = new ExactCanvasView(new Context(), new SceneState(), new TextMeasurer(1, null, null),
                new ImageStore(), new ExactVectorRenderer(new android.content.res.AssetManager()), new ExactThemeState(),
                (revision, id, generation) -> Unit.INSTANCE, (id, y) -> Unit.INSTANCE,
                (revision, id, generation, kind, value) -> Unit.INSTANCE, () -> Unit.INSTANCE);
        return canvas;
    }

    private static <T> T bare(Class<T> type) throws ReflectiveOperationException {
        var unsafe = sun.misc.Unsafe.class.getDeclaredField("theUnsafe");
        unsafe.setAccessible(true);
        return type.cast(((sun.misc.Unsafe) unsafe.get(null)).allocateInstance(type));
    }

    private static void set(Object owner, String name, Object value) throws ReflectiveOperationException {
        var field = owner.getClass().getDeclaredField(name);
        field.setAccessible(true);
        field.set(owner, value);
    }

    /** The engine hears of a sheet that moved in the page, and of nothing else. */
    private static void reports() throws ReflectiveOperationException, InterruptedException {
        ExactCanvasView page = canvas();
        page.setSizeForTest(400, 800);
        ExactCanvasView sheet = canvas();
        var held = bare(ExactDialogHost.PresentedDialog.class);
        set(held, "spec", new ExactDialogHost.DialogSpec(7, 2, 3, true, 2, 1, 0, 0, "", "", "", List.of()));
        set(held, "sheetCanvas", sheet);
        var presented = new LinkedHashMap<Integer, ExactDialogHost.PresentedDialog>();
        var host = bare(ExactDialogHost.class);
        var owner = new OwnerGate("LayerPlacesTest");
        set(host, "presented", presented);
        set(host, "owner", owner);
        set(host, "handleProvider", (Function0<Long>) () -> 1L);
        set(host, "hostCanvas", (Function0<ExactCanvasView>) () -> page);
        LayerNative.SHOWN.clear();
        LayerPlacesKt.tellPlaces(host);
        heard(owner, 0, "a page without a sheet");
        presented.put(7, held);
        LayerPlacesKt.followPlace(host, sheet);
        sheet.setScreenLocForTest(0, 90);
        sheet.getViewTreeObserver().dispatchOnPreDraw();
        heard(owner, 0, "a sheet without a size");
        sheet.setSizeForTest(400, 200);
        for (int frame = 0; frame < 3; frame++) sheet.getViewTreeObserver().dispatchOnPreDraw();
        heard(owner, 1, "a sheet that got its size");
        LayerPlacesKt.tellPlaces(host);
        heard(owner, 1, "a scene that moved no sheet");
        page.setScreenLocForTest(0, 30);
        sheet.getViewTreeObserver().dispatchOnPreDraw();
        heard(owner, 2, "a page that moved under the sheet");
        page.setScreenLocForTest(0, 50);
        page.getViewTreeObserver().dispatchOnPreDraw();
        heard(owner, 3, "a page that moved while its sheet drew nothing");
        presented.clear();
        for (int frame = 0; frame < 2; frame++) page.getViewTreeObserver().dispatchOnPreDraw();
        LayerPlacesKt.tellPlaces(host);
        heard(owner, 4, "a sheet that closed");
        owner.close(() -> Unit.INSTANCE);
    }

    private static void heard(OwnerGate owner, int reports, String what) throws InterruptedException {
        var done = new CountDownLatch(1);
        owner.post(done::countDown);
        done.await();
        int found = LayerNative.SHOWN.size();
        if (found != reports) throw new AssertionError(what + ": " + found + " reports for " + reports);
    }
}
