package android.webkit;

public class CookieManager {
    private static final CookieManager only = new CookieManager();
    private boolean written;
    public static CookieManager getInstance() { return only; }
    public void flush() { written = true; }
    /** Whether they went to storage since the last question. */
    public boolean hasCookies() {
        boolean answer = written;
        written = false;
        return answer;
    }
}
