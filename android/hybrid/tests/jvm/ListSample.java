package exact.android;

import java.util.Arrays;

/** Run with the canvas JNI library and the wire from the hinge fixture. */
class Native {
    static native long gestureCreate(double slop);
    static native void gestureDestroy(long handle);
    static native boolean gestureSampleTransform(long handle, long key, double now, double[] row);

    public static void main(String[] args) {
        System.load(args[0]);
        long handle = gestureCreate(8);
        long key = (1L << 32) + 2;
        try {
            if (KeyframesNative.play(handle, key, args[1], 0, false) != 1) throw new AssertionError("play");
            double[] row = new double[15];
            Arrays.fill(row, -123);
            if (!gestureSampleTransform(handle, key, 0.5, row)) throw new AssertionError("clock stopped");
            double[] expected = {4, 2, 1.5, 15, 0.875, Double.NaN, 0, 0, 1.5, 1, 0, Math.tan(Math.PI / 8), 1, 0, 0};
            for (int i = 0; i < row.length; i++) {
                if (Double.compare(row[i], expected[i]) != 0 && !(Math.abs(row[i] - expected[i]) < 1e-5)) {
                    throw new AssertionError("slot " + i + " in " + Arrays.toString(row));
                }
            }
            if (KeyframesNative.play(handle, key, "", 0.5, false) != 1) throw new AssertionError("stop");
            gestureSampleTransform(handle, key, 0.5, row);
            for (int i = 9; i < row.length; i++) {
                if (!Double.isNaN(row[i])) throw new AssertionError("stale slot " + i);
            }
        } finally {
            gestureDestroy(handle);
        }
    }
}

class KeyframesNative {
    static native int play(long handle, long node, String wire, double now, boolean still);
}
