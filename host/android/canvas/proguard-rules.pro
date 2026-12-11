-keep class dev.exact.canvas.Native { *; }
# The reader as written: R8 may not inline or merge across its methods. Without ExoPlayer in the program R8 inlined into
# Layers.sample (and the frame callbacks) a shape ART's compiler leaves to the interpreter (main thread +55 ms/s on crypto).
# Android 10 and 11's code (Legacy.kt, LegacyGlyphs.kt) is the app's to keep, below Android 12 only
# (app/proguard-legacy.pro); for any other app R8 folds each SDK_INT check that leads there and drops it.
-keep class !dev.exact.canvas.Legacy*,dev.exact.canvas.** { *; }

# The verifier is called through JNI.
-keep,includedescriptorclasses class org.rustls.platformverifier.** { *; }

# Keep Back dispatcher frames inspected by ModuleOwners.directFromProbe() across Activity 1.9 and 1.12+.
-keep class androidx.activity.OnBackPressedDispatcher { *; }
-keep class androidx.activity.OnBackPressedDispatcher$** { *; }
-keep class androidx.activity.OnBackPressedCallback { *; }
-keep class androidx.activity.OnBackPressedCallback$** { *; }
-dontwarn androidx.navigationevent.**
-keep class androidx.navigationevent.** { *; }
