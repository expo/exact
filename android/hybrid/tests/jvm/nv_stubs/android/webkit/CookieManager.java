package android.webkit;

public class CookieManager {
    private static final CookieManager only = new CookieManager();
    private boolean written;
    public static CookieManager getInstance() { return only; }
    public void flush() { written = true; }
    /** Whether they are in storage. */
    public boolean hasCookies() { return written; }
}
