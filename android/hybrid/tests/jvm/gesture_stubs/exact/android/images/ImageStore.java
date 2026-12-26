package exact.android.images;

import android.graphics.Bitmap;

/** Holds a square picture for every URL. */
public final class ImageStore {
    public Bitmap getOrFetch(String url, int width, int height, int fit) {
        return Bitmap.createBitmap(100, 100, Bitmap.Config.ARGB_8888);
    }
}
