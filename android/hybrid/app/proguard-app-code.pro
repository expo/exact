# Opt-in R8 keep rules for APKs that ship compiled app code (`app.rs`, LLP 1279, P9).
-keep class exact.android.AppCodeNative {
    public static native <methods>;
}
-keep class exact.android.LibraryHttpNative {
    public static native <methods>;
}
-keep class exact.android.LibraryServicesNative {
    public static native <methods>;
}
-keep class exact.android.LibraryServicesHost {
    public byte[] call(int, long, long, byte[]);
}
-keep class exact.android.LibraryBackgroundService {
    public <init>();
}
-keep class exact.android.LibraryHttpFactory {
    public exact.android.LibraryHttpPool open(long);
}
-keep interface exact.android.LibraryHttpPool {
    public void start(long, java.nio.ByteBuffer, java.nio.ByteBuffer, int, long, boolean);
    public void cancel(long);
    public void close();
}
-keepclassmembers class * implements exact.android.LibraryHttpPool {
    public void start(long, java.nio.ByteBuffer, java.nio.ByteBuffer, int, long, boolean);
    public void cancel(long);
    public void close();
}
-keep class exact.android.AppHttpNative {
    public static native <methods>;
}
-keep class exact.android.AppHttpClient {
    public byte[] step(int, long, java.nio.ByteBuffer);
}
