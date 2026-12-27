package exact.android.images;

import android.graphics.Bitmap;

/** Holds a square picture for every URL. */
public final class ImageStore {
    public int side = 100;

    public Bitmap getOrFetch(String url, int width, int height, int fit) {
        return Bitmap.createBitmap(side, side, Bitmap.Config.ARGB_8888);
    }
}
