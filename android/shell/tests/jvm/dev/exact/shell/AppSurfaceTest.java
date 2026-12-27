package dev.exact.shell;

import android.app.Activity;
import android.graphics.Insets;
import android.graphics.PixelFormat;
import android.graphics.SurfaceTexture;
import android.view.Surface;

class ExactWorldSurface {
    interface Listener {}
    final Object handleLock = new Object();
    long handle;
    Object holder;
    Surface surface;
    Insets insets;
    int width, height;

    ExactWorldSurface(Activity activity, Listener listener) {}
    void open(String name) {}
    void canvasInsets(Insets value) { insets = value; }
    void windowCreated(Object key, Surface next) {
        assert holder == null;
        holder = key;
        surface = next;
    }
    void windowChanged(Object key, int format, int w, int h) {
        assert key == holder && format == PixelFormat.RGBA_8888;
        width = w;
        height = h;
    }
    void windowDestroyed(Object key) {
        assert key == holder;
        holder = null;
    }
}

public final class AppSurfaceTest {
    public static void main(String[] args) {
        ExactAppSurface app = new ExactAppSurface(null, "meter", null, null, null);
        assert app.insets == Insets.NONE;
        SurfaceTexture a = new SurfaceTexture();
        if (args[0].equals("empty")) {
            assert app.onSurfaceTextureDestroyed(a);
            return;
        }
        app.onSurfaceTextureAvailable(a, 32, 24);
        assert app.width == 32 && app.height == 24;
        Surface first = app.surface;
        SurfaceTexture b = new SurfaceTexture();
        app.onSurfaceTextureAvailable(b, 48, 32);
        assert first.releases == 1 && app.holder == b;
        assert app.onSurfaceTextureDestroyed(a);
        app.onSurfaceTextureSizeChanged(b, 96, 64);
        assert app.width == 96 && app.height == 64;
        assert app.onSurfaceTextureDestroyed(b);
        assert app.onSurfaceTextureDestroyed(b);
        assert app.surface.releases == 1 && app.holder == null;
    }
}
