package android.net.http;

public abstract class UploadDataSink {
    public abstract void onReadSucceeded(boolean finalChunk);
    public abstract void onReadError(Exception error);
    public abstract void onRewindSucceeded();
    public abstract void onRewindError(Exception error);
}
