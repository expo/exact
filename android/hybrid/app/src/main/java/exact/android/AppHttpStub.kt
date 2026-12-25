@file:Suppress("UNUSED_PARAMETER")
package exact.android

internal const val APP_HTTP = false

internal fun installAppHttp(handle: Long, waker: AuthFenceWaker) {}

internal fun wakeAppHttp(handle: Long, nowMs: Long): Boolean = false
