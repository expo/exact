# The protobuf runtime reads message fields by name.
-keepclassmembers class ** extends com.google.protobuf.GeneratedMessageLite {
    <fields>;
}

# The native graph calls these entry points through JNI.
-keep public interface com.google.mediapipe.framework.* { public *; }
-keep class com.google.mediapipe.framework.Packet {
    public static *** create(...);
    public long getNativeHandle();
    public void release();
}
-keep class com.google.mediapipe.framework.PacketCreator {
    *** releaseWithSyncToken(...);
}
-keep class com.google.mediapipe.framework.MediaPipeException {
    <init>(int, byte[]);
}
-keep class com.google.mediapipe.framework.ProtoUtil$SerializedMessage { *; }

# Flogger walks the caller stack to identify the graph logger.
-keep class com.google.common.flogger.FluentLogger { *; }
-keep class com.google.common.flogger.backend.system.StackBasedCallerFinder { *; }
