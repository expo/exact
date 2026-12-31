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

internal fun bindKotlinAndroidContext(context: Context) {
    try {
        val bridge = Class.forName("exact.app.JniBridge", true, context.classLoader)
        bridge.getMethod("setAndroidContext", Any::class.java).invoke(null, context.applicationContext)
    } catch (_: Throwable) {
        // Non-Kotlin compiled app code (Rust/C) does not ship `exact.app.JniBridge`.
    }
}

internal fun installAppCode(handle: Long, context: Context, waker: AuthFenceWaker, nowMs: Long) {
    bindKotlinAndroidContext(context)
    check(installEditedAppCode(handle, context, waker, nowMs)) {
        "Could not load the compiled app code library"
    }
}

internal fun wakeAppCode(handle: Long, nowMs: Long): Boolean = AppCodeNative.wake(handle, nowMs)
