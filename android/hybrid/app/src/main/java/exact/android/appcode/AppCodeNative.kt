package exact.android

import android.content.Context

internal const val APP_CODE = true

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
    val (path, loader) = editedAppCodeLoader(context)
    check(AppCodeNative.install(handle, path, loader, waker, nowMs)) {
        "Could not load the compiled app code library"
    }
}

internal fun wakeAppCode(handle: Long, nowMs: Long): Boolean = AppCodeNative.wake(handle, nowMs)
