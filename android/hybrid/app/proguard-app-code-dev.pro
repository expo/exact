# A development build of `app.rs` has this class, which loads edited code (LLP 1279 D2). The APK
# check refuses its name in any other build.
-keep class exact.android.AppCodeDevKt {
    java.lang.String editedAppCode(android.content.Context);
}
