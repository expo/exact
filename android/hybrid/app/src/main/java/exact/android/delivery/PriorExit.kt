package exact.android

import android.app.ActivityManager
import android.app.ApplicationExitInfo
import android.content.Context
import android.os.Build

/**
 * How the system says an earlier launch ended (API 30): [boot] names the launch, or is 0, and
 * [crashed] has the milliseconds from its start to its crash, or -1 if it did not crash.
 *
 * Without a report, a launch that ended before its first frame counts against the update it ran,
 * and one that ended later does not. Below API 30 there is never a report.
 */
internal class PriorExit(val boot: Long, val crashed: Long) {
    companion object {
        private const val LAUNCH = "exact.launch"

        /** Names this launch in the system's report of the process's end. */
        fun name(app: Context, boot: Long) {
            if (Build.VERSION.SDK_INT < 30) return
            val name = "$LAUNCH $boot ${System.currentTimeMillis()}"
            app.getSystemService(ActivityManager::class.java).setProcessStateSummary(name.toByteArray())
        }

        fun read(app: Context): PriorExit {
            if (Build.VERSION.SDK_INT >= 30) {
                val exits = app.getSystemService(ActivityManager::class.java)
                    .getHistoricalProcessExitReasons(app.packageName, 0, 8)
                for (exit in exits) {
                    val name = String(exit.processStateSummary ?: continue).split(' ')
                    if (name.size != 3 || name[0] != LAUNCH) continue
                    val boot = name[1].toLongOrNull() ?: continue
                    val started = name[2].toLongOrNull() ?: continue
                    return of(boot, exit.timestamp - started, exit.reason, exit.status)
                }
            }
            return PriorExit(0, -1)
        }

        fun of(boot: Long, ranMs: Long, reason: Int, status: Int): PriorExit = when (reason) {
            ApplicationExitInfo.REASON_CRASH,
            ApplicationExitInfo.REASON_CRASH_NATIVE,
            ApplicationExitInfo.REASON_ANR,
            ApplicationExitInfo.REASON_INITIALIZATION_FAILURE -> PriorExit(boot, maxOf(ranMs, 0))
            // Some devices report the end of a process that ran out of memory as SIGKILL.
            ApplicationExitInfo.REASON_SIGNALED -> PriorExit(boot, if (status == 9) -1 else maxOf(ranMs, 0))
            // The app ended itself: a launch without a first frame counts, a later one does not.
            ApplicationExitInfo.REASON_EXIT_SELF, ApplicationExitInfo.REASON_UNKNOWN -> PriorExit(0, -1)
            // The user, an update of the APK, or the system's need for memory ended it.
            else -> PriorExit(boot, -1)
        }
    }
}
