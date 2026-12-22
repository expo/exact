package exact.android

import android.os.Handler
import android.os.Looper
import java.time.Instant
import java.util.TimeZone

internal const val WATCH_OFFSET = true

/** Refreshes when the zone next changes its offset. Android broadcasts nothing for daylight saving. */
internal abstract class OffsetWake {
    private val main = Handler(Looper.getMainLooper())
    private var wake: Runnable? = null

    fun watchOffset(owner: OwnerGate, handleProvider: () -> Long, elapsedMs: () -> Long, onChanged: () -> Unit) {
        wake = Runnable {
            armOffset(TimeZone.getDefault())
            owner.post {
                val h = handleProvider()
                if (owner.isClosed() || h == 0L) return@post
                if (offsetSample().refresh(h, elapsedMs())) onChanged()
            }
        }
        armOffset(TimeZone.getDefault())
    }

    /** Arm before sampling, so a change between the two still wakes. */
    fun armOffset(zone: TimeZone) {
        val wake = wake ?: return
        main.removeCallbacks(wake)
        val now = System.currentTimeMillis()
        val next = zone.toZoneId().rules.nextTransition(Instant.ofEpochMilli(now)) ?: return
        main.postDelayed(wake, next.instant.toEpochMilli() - now)
    }

    fun cancelOffset() {
        wake?.let { main.removeCallbacks(it) }
        wake = null
    }

    internal companion object {
        /** NaN keeps the launch time: only the offset has changed. */
        fun offsetSample() = ExactWallClock.sample().copy(epochMs = Double.NaN)
    }
}
