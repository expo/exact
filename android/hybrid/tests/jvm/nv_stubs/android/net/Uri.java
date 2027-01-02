package android.net;

public class Uri implements android.os.Parcelable {
    public int describeContents() { return 0; }
    public void writeToParcel(android.os.Parcel out, int flags) { throw new UnsupportedOperationException(); }
    public String getQueryParameter(String key) {
        String query = uri.getRawQuery();
        if (query == null || !query.startsWith(key + "=")) return null;
        return java.net.URLDecoder.decode(query.substring(key.length() + 1), java.nio.charset.StandardCharsets.UTF_8);
    }
    public String getAuthority() { return uri.getAuthority(); }
    public java.util.List<String> getPathSegments() { return java.util.List.of(uri.getPath().substring(1).split("/")); }
    public String getLastPathSegment() { var parts = getPathSegments(); return parts.get(parts.size() - 1); }
    public static String encode(String text) {
        return java.net.URLEncoder.encode(text, java.nio.charset.StandardCharsets.UTF_8).replace("+", "%20");
    }
    public Uri normalizeScheme() {
        String scheme = getScheme();
        return scheme == null ? this : parse(scheme.toLowerCase(java.util.Locale.ROOT) + text.substring(scheme.length()));
    }

    private final java.net.URI uri;

    private final String text;

    // java.net.URI refuses an address that ends before its host.
    private Uri(String value) {
        text = value;
        uri = java.net.URI.create(value.matches("https?:/{0,2}") ? "http:///" : value);
    }
    public static Uri parse(String value) { return new Uri(value); }
    public String getScheme() { return uri.getScheme(); }
    public String getHost() { return uri.getHost() == null && text.contains("://") ? "" : uri.getHost(); }
    @Override public String toString() { return text; }
}
