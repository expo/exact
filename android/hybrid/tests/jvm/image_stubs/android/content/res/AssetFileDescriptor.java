package android.content.res;

import android.os.ParcelFileDescriptor;

public class AssetFileDescriptor {
    public final ParcelFileDescriptor file;

    public AssetFileDescriptor(ParcelFileDescriptor file, long start, long length) {
        if (length != file.rest.length) throw new IllegalArgumentException(start + " + " + length);
        this.file = file;
    }
}
