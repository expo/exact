package exact.modules.exact_sign_in

internal fun legacyGoogle(
    activity: android.app.Activity, hashed: String, signal: android.os.CancellationSignal,
    reply: GoogleReply,
) {
    throw exact.android.ExactCallFailure("Unavailable", "Enable google.androidLegacy for Android 10 through 13")
}
