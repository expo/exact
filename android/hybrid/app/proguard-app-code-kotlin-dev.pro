# In `exact dev android` with `app.kt`, edited DEX classes load against the APK's `exact.app` and
# `kotlin` runtime classes, so R8 keeps their names and members intact for live reloads.
-keep class exact.app.** { *; }
-keep class kotlin.** { *; }
-dontwarn kotlin.**
