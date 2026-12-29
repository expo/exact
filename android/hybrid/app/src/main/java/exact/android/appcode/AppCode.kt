@file:Suppress("NOTHING_TO_INLINE", "UNUSED_PARAMETER")
package exact.android

import android.content.Context

internal const val APP_CODE = true
internal const val APP_CODE_DEV = false

internal object AppCodeNative {
    @JvmStatic external fun install(
        handle: Long,
        path: String?,
        classLoader: ClassLoader,
        waker: AuthFenceWaker,
        nowMs: Long,
    ): Boolean

    @JvmStatic external fun wake(handle: Long, nowMs: Long): Boolean
}

internal fun installAppCode(handle: Long, context: Context, waker: AuthFenceWaker, nowMs: Long) {
    check(AppCodeNative.install(handle, null, context.classLoader, waker, nowMs)) {
        "Could not load app.rs library"
    }
}

internal fun wakeAppCode(handle: Long, nowMs: Long): Boolean = AppCodeNative.wake(handle, nowMs)

internal inline fun loadDevNav(context: Context): ByteArray? = null

internal inline fun saveDevNav(context: Context, handle: Long) {}
