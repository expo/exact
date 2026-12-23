package android.content.res;

import android.util.DisplayMetrics;

public class Resources {
    public String linkLabel;
    public static Resources getSystem() { return new Resources(); }
    public int getIdentifier(String name, String type, String pkg) {
        return "granularity_label_link".equals(name) && "string".equals(type) && "android".equals(pkg) ? 1 : 0;
    }
    public CharSequence getText(int id, CharSequence fallback) {
        return id == 1 && linkLabel != null ? linkLabel : fallback;
    }

    private final DisplayMetrics metrics = new DisplayMetrics();
    public DisplayMetrics getDisplayMetrics() { return metrics; }
}
