package dev.exact.shell;

import android.app.Activity;

/**
 * The view of a canvas that an app's own Rust type draws (LLP 1009). It passes the canvas's
 * arguments on, and gives the messages that the type sends.
 */
public final class ExactAppSurface extends ExactWorldSurface {
    private static native void nativeSetArgs(long handle, byte[] args);
    private static native String nativeTakeMessage(long handle);

    private final Runnable heard;

    /** {@code heard} runs on the surface's frame thread, and says that a message waits. */
    public ExactAppSurface(Activity activity, String name, Listener listener, Runnable heard) {
        super(activity, listener);
        this.heard = heard;
        open(name);
    }

    public void setArgs(byte[] args) {
        synchronized (handleLock) {
            if (handle != 0) nativeSetArgs(handle, args);
        }
    }

    /** The oldest message that waits, or null. */
    public String takeMessage() {
        synchronized (handleLock) {
            return handle == 0 ? null : nativeTakeMessage(handle);
        }
    }

    private void onNativeMessage() {
        heard.run();
    }
}
