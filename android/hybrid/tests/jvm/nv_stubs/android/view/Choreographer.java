package android.view;

public final class Choreographer {
    public interface FrameCallback {
        void doFrame(long nanos);
    }

    private static final Choreographer instance = new Choreographer();
    public static Choreographer getInstance() { return instance; }
    public final java.util.ArrayDeque<FrameCallback> pending = new java.util.ArrayDeque<>();
    public void postFrameCallback(FrameCallback callback) { pending.add(callback); }
    public void removeFrameCallback(FrameCallback callback) { pending.remove(callback); }
}
