package exact.android;

import android.content.Context;
import android.view.View;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.List;
import kotlin.Triple;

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
        System.out.println("LayerPlacesTest passed");
    }
}
