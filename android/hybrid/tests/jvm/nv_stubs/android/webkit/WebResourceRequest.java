package android.webkit;

public interface WebResourceRequest {
    android.net.Uri getUrl();
    String getMethod();
    boolean isForMainFrame();
    boolean hasGesture();
    boolean isRedirect();
}
