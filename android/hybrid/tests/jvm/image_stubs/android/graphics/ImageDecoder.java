package android.graphics;

import android.content.res.AssetManager;
import java.io.File;
import java.io.IOException;
import javax.imageio.ImageIO;

// Use the JVM's PNG reader for the asset boundary. Android's target sizing is outside this test.
public class ImageDecoder {
    public record Source(File file) {}
    public static class ImageInfo {}
    public interface OnHeaderDecodedListener {
        void onHeaderDecoded(ImageDecoder decoder, ImageInfo info, Source source);
    }

    public static Source createSource(AssetManager assets, String path) {
        return new Source(new File(assets.root(), path));
    }

    public static Bitmap decodeBitmap(Source source, OnHeaderDecodedListener listener) throws IOException {
        var image = ImageIO.read(source.file());
        if (image == null) throw new IOException("invalid image");
        return Bitmap.createBitmap(image.getWidth(), image.getHeight(), Bitmap.Config.ARGB_8888);
    }
}
