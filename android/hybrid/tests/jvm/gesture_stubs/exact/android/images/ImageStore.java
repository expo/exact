package exact.android.images;

import android.graphics.Bitmap;

/** Holds a square picture unless the URL is still loading. */
public final class ImageStore {
    public int side = 100;

    public Bitmap getOrFetch(String url, int width, int height, int fit) {
        if (url.isEmpty() || url.equals("loading")) return null;
        return Bitmap.createBitmap(side, side, Bitmap.Config.ARGB_8888);
    }
}
