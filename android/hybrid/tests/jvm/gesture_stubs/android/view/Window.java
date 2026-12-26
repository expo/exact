package android.view;

/** Installing the decor reads the theme's contrast setting, as Android's window does. */
public final class Window {
    private final View decor;
    private boolean installed;
    private boolean contrast;

    public Window(View decor) { this.decor = decor; }

    public View peekDecorView() { return installed ? decor : null; }

    public View getDecorView() {
        if (!installed) contrast = true;
        installed = true;
        return decor;
    }

    public void setNavigationBarContrastEnforced(boolean enforced) { contrast = enforced; }
    public boolean isNavigationBarContrastEnforced() { return contrast; }
    public void setDecorFitsSystemWindows(boolean fits) {}
    public void setStatusBarColor(int color) {}
    public void setNavigationBarColor(int color) {}
}
