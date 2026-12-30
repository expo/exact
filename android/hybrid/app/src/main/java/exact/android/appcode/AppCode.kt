@file:Suppress("NOTHING_TO_INLINE", "UNUSED_PARAMETER")
package exact.android

import android.content.Context

internal const val APP_CODE_DEV = false

/** The app has only the library in its APK. */
internal inline fun editedAppCode(context: Context): String? = null

internal inline fun installEditedAppCode(
    handle: Long,
    context: Context,
    waker: AuthFenceWaker,
    nowMs: Long,
): Boolean = AppCodeNative.install(handle, null, context.classLoader, waker, nowMs)

internal typealias PageSlot = Any

internal inline fun keptPage(context: Context): PageSlot? = null

internal inline fun PageSlot.read(): ByteArray? = null

internal inline fun PageSlot.write(handle: Long) {}
