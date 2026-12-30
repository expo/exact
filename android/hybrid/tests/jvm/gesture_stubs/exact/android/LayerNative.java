package exact.android;

import java.util.ArrayList;
import java.util.List;

/** Keeps each report instead of calling the library. */
public final class LayerNative {
    static final List<byte[]> SHOWN = new ArrayList<>();

    public static void show(long handle, byte[] layers) {
        SHOWN.add(layers);
    }
}
