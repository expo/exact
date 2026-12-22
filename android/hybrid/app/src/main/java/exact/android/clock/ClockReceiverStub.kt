@file:Suppress("NOTHING_TO_INLINE", "UNUSED_PARAMETER")
package exact.android

import android.content.BroadcastReceiver

internal const val WATCH_OFFSET = false
internal typealias ClockReceiver = BroadcastReceiver

internal inline fun ClockReceiver.rememberOffset(overrideZoneId: String?) {}
internal inline fun ClockReceiver.skipTick(action: String?, paused: Boolean) = false
