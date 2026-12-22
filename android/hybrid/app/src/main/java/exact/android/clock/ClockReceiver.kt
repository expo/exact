package exact.android

import android.content.BroadcastReceiver
import android.content.Intent
import java.util.TimeZone

internal const val WATCH_OFFSET = true

internal abstract class ClockReceiver : BroadcastReceiver() {
    private var offset = currentOffset()

    fun rememberOffset(overrideZoneId: String?) {
        offset = currentOffset(ExactWallClock.resolveTimeZone(overrideZoneId))
    }

    fun skipTick(action: String?, paused: Boolean): Boolean =
        action == Intent.ACTION_TIME_TICK && (paused || currentOffset() == offset)

    private fun currentOffset(zone: TimeZone = TimeZone.getDefault()) =
        ExactWallClock.offsetMinutes(zone, System.currentTimeMillis())
}
