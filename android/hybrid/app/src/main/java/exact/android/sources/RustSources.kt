@file:JvmName("RustSources")
package exact.android

internal const val RUST_SOURCES = true

internal fun queryOwner(context: android.content.Context, waker: AuthFenceWaker): AuthFenceWaker {
    if (KEEPS_SECRETS) installKeptSecrets(context.applicationContext)
    return queryFolders(context, waker)
}

internal external fun wake(handle: Long, nowMs: Long): Boolean

internal external fun createStandalone(
    plan: ByteArray, kept: ByteArray?, width: Float, height: Float, font: WindowFont,
    top: Float, right: Float, bottom: Float, left: Float, preferences: WindowPreferences,
    measurer: TextMeasurer, waker: AuthFenceWaker,
): Long
