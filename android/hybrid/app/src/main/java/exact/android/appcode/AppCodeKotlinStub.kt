@file:Suppress("NOTHING_TO_INLINE")
package exact.android

import android.content.Context

/** Native (`app.rs`, `app.c`) development builds carry nothing of the Kotlin DEX loader (P9). */
internal inline fun installEditedAppCode(
    handle: Long,
    context: Context,
    waker: AuthFenceWaker,
    nowMs: Long,
): Boolean = AppCodeNative.install(handle, editedAppCode(context), context.classLoader, waker, nowMs)
