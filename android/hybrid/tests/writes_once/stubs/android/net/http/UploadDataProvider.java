package android.net.http;

import java.nio.ByteBuffer;

public abstract class UploadDataProvider implements java.io.Closeable {
    public abstract long getLength();
    public abstract void read(UploadDataSink sink, ByteBuffer buffer);
    public abstract void rewind(UploadDataSink sink);
    public void close() {}
}
