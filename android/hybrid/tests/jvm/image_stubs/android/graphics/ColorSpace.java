package android.graphics;

/** Android's names of colour spaces, of which these files have one. */
public record ColorSpace(Named named) {
    public enum Named { SRGB }

    public static ColorSpace get(Named named) {
        return new ColorSpace(named);
    }
}
