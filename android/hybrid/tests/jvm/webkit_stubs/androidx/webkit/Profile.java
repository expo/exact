package androidx.webkit;

import android.webkit.CookieManager;

public class Profile {
    private final String name;
    Profile(String name) { this.name = name; }
    public String getName() { return name; }
    public CookieManager getCookieManager() { return CookieManager.getInstance(); }
}
