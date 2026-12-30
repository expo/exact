package test.clip;

import android.app.Activity;
import android.content.*;
import android.database.Cursor;
import android.graphics.Bitmap;
import android.net.Uri;
import android.os.*;
import java.io.*;
import java.util.zip.CRC32;

/** Start with a string extra named kind. The Paste picture app reads this app's private provider. */
public class Copy extends Activity {
    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        String kind = getIntent().getStringExtra("kind");
        Uri uri = Uri.parse("content://test.clip/" + kind + ".png");
        ClipData clip = kind.equals("text") ? ClipData.newPlainText("sample", "text")
            : ClipData.newUri(getContentResolver(), "sample", uri);
        getSystemService(ClipboardManager.class).setPrimaryClip(clip);
        finish();
    }

    public static class Pictures extends ContentProvider {
        public boolean onCreate() { return true; }
        public String getType(Uri uri) { return uri.getPath().equals("/jpeg.png") ? "image/jpeg" : "image/png"; }
        public Cursor query(Uri uri, String[] cols, String where, String[] args, String order) { return null; }
        public Uri insert(Uri uri, ContentValues values) { throw new UnsupportedOperationException(); }
        public int delete(Uri uri, String where, String[] args) { throw new UnsupportedOperationException(); }
        public int update(Uri uri, ContentValues values, String where, String[] args) { throw new UnsupportedOperationException(); }

        @Override public ParcelFileDescriptor openFile(Uri uri, String mode) throws FileNotFoundException {
            String path = uri.getPath();
            if (path.equals("/denied.png")) throw new SecurityException();
            if (path.equals("/slow.png")) SystemClock.sleep(4000);
            File file = new File(getContext().getCacheDir(), "sample-" + uri.getLastPathSegment());
            try (FileOutputStream out = new FileOutputStream(file)) {
                if (path.equals("/fake.png")) {
                    out.write(42);
                } else if (path.equals("/huge.png")) {
                    out.getChannel().position(64L << 20);
                    out.write(0);
                } else if (path.equals("/pixels.png")) {
                    // A valid IHDR and the start of IDAT let Android report the size before decoding.
                    DataOutputStream png = new DataOutputStream(out);
                    png.writeLong(0x89504e470d0a1a0aL);
                    png.writeInt(13);
                    byte[] header = {'I','H','D','R', 0,0,35,40, 0,0,35,40, 8,2,0,0,0};
                    CRC32 crc = new CRC32();
                    crc.update(header);
                    png.write(header);
                    png.writeInt((int) crc.getValue());
                    png.writeInt(1);
                    png.writeBytes("IDAT");
                    png.writeByte(0);
                } else {
                    boolean jpeg = path.equals("/jpeg.png");
                    Bitmap bitmap = Bitmap.createBitmap(16, 8, Bitmap.Config.ARGB_8888);
                    bitmap.eraseColor(jpeg ? 0xff00ff00 : 0xffff0000);
                    bitmap.compress(jpeg ? Bitmap.CompressFormat.JPEG : Bitmap.CompressFormat.PNG, 100, out);
                    bitmap.recycle();
                }
            } catch (IOException error) {
                throw new FileNotFoundException();
            }
            return ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY);
        }
    }
}
