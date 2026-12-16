package exact.android

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.Build
import java.util.Locale
import java.util.TimeZone

internal const val EXACT_WALL_CLOCK = true
internal typealias WallClockSlot = ExactWallClock

internal fun wallClockHost(
    context: Context,
    owner: OwnerGate,
    handleProvider: () -> Long,
    elapsedMs: () -> Long,
    onChanged: () -> Unit,
): WallClockSlot = ExactWallClock(context, owner, handleProvider, elapsedMs, onChanged)

/**
 * Opt-in JNI bridge seeding and refreshing `exactTime()` host facts on Android (`LLP 1027.000.000`,
 * `P9`). Linked only into APKs whose plan reads `exactTime()` (`--cfg exact_wall_clock`).
 */
internal object WallClockNative {
    @JvmStatic external fun seedLaunch(
        epochMs: Double,
        utcOffsetMinutes: Double,
        timeZone: String,
        locale: String,
        formatLocale: String,
    )

    @JvmStatic external fun refresh(
        handle: Long,
        nowMs: Long,
        epochMs: Double,
        utcOffsetMinutes: Double,
        timeZone: String,
        locale: String,
        formatLocale: String,
    ): Boolean
}

internal data class WallClockSnapshot(
    val epochMs: Double,
    val utcOffsetMinutes: Double,
    val timeZone: String,
    val locale: String,
    val formatLocale: String,
)

/**
 * Session-scoped Android wall-clock, time zone, and locale observer (`LLP 1027.000.000`, `P12`).
 *
 * Seeds `WallClockNative.seedLaunch` on the owner thread right before session open so turn 0
 * observes the device's Unix timestamp, UTC offset, IANA time zone, and BCP 47 locale, then
 * listens for `ACTION_TIMEZONE_CHANGED` / `ACTION_TIME_CHANGED`, locale configuration changes,
 * and post-background resumes to refresh live `exactTime()` readers.
 */
internal class ExactWallClock(
    private val context: Context,
    private val owner: OwnerGate,
    private val handleProvider: () -> Long,
    private val elapsedMs: () -> Long,
    private val onChanged: () -> Unit,
) {
    @Volatile private var destroyed = false
    private var pausedOnce = false
    private var receiver: BroadcastReceiver? = null

    fun seedLaunchOnOwner() {
        if (destroyed) return
        val snapshot = sample()
        try {
            WallClockNative.seedLaunch(
                snapshot.epochMs,
                snapshot.utcOffsetMinutes,
                snapshot.timeZone,
                snapshot.locale,
                snapshot.formatLocale,
            )
        } catch (_: UnsatisfiedLinkError) {
        }
    }

    fun register() {
        if (destroyed || receiver != null) return
        val r = object : BroadcastReceiver() {
            override fun onReceive(ctx: Context?, intent: Intent?) {
                val overrideZone = if (intent?.action == Intent.ACTION_TIMEZONE_CHANGED) {
                    intent.getStringExtra("time-zone")?.takeIf { it.isNotBlank() }
                } else {
                    null
                }
                postRefresh(overrideZone)
            }
        }
        val filter = IntentFilter().apply {
            addAction(Intent.ACTION_TIMEZONE_CHANGED)
            addAction(Intent.ACTION_TIME_CHANGED)
        }
        if (Build.VERSION.SDK_INT >= 33) {
            context.registerReceiver(r, filter, Context.RECEIVER_NOT_EXPORTED)
        } else {
            @Suppress("DEPRECATION", "UnspecifiedRegisterReceiverFlag")
            context.registerReceiver(r, filter)
        }
        receiver = r
    }

    fun onPause() {
        pausedOnce = true
    }

    fun onResume() {
        if (pausedOnce) {
            postRefresh()
        }
    }

    fun onConfigurationChanged() {
        postRefresh()
    }

    fun onDestroy() {
        destroyed = true
        val r = receiver ?: return
        receiver = null
        try {
            context.unregisterReceiver(r)
        } catch (_: IllegalArgumentException) {
        }
    }

    private fun postRefresh(overrideZoneId: String? = null) {
        if (destroyed) return
        owner.post {
            if (destroyed || owner.isClosed()) return@post
            val h = handleProvider()
            if (h == 0L) return@post
            val snapshot = sample(timeZone = resolveTimeZone(overrideZoneId))
            val changed = try {
                WallClockNative.refresh(
                    h,
                    elapsedMs(),
                    snapshot.epochMs,
                    snapshot.utcOffsetMinutes,
                    snapshot.timeZone,
                    snapshot.locale,
                    snapshot.formatLocale,
                )
            } catch (_: UnsatisfiedLinkError) {
                false
            }
            if (changed) onChanged()
        }
    }

    internal companion object {
        /**
         * Prefer the `time-zone` extra from `ACTION_TIMEZONE_CHANGED` when it names a valid zone
         * so an in-process broadcast never races with `TimeZone.getDefault()` updates.
         */
        fun resolveTimeZone(
            overrideId: String?,
            fallback: TimeZone = TimeZone.getDefault(),
        ): TimeZone {
            val id = overrideId?.trim()?.takeIf { it.isNotEmpty() } ?: return fallback
            val resolved = TimeZone.getTimeZone(id)
            return if (
                resolved.id == id ||
                id.equals("GMT", ignoreCase = true) ||
                id.equals("UTC", ignoreCase = true)
            ) {
                resolved
            } else {
                fallback
            }
        }

        /** Minutes east of UTC for `timeZone` at `epochMs` (e.g. `+480.0` for `Asia/Singapore`). */
        fun offsetMinutes(timeZone: TimeZone, epochMs: Long): Double {
            val minutes = timeZone.getOffset(epochMs).toDouble() / 60_000.0
            return if (minutes == 0.0) 0.0 else minutes
        }

        /** Normalize a Java `Locale` to a BCP 47 tag, returning empty when undetermined (`und`). */
        fun normalizeLanguageTag(locale: Locale): String {
            val tag = locale.toLanguageTag()
            if (tag.isEmpty() || tag.equals("und", ignoreCase = true)) return ""
            return tag
        }

        /** Capture the current wall-clock, time zone, and display/format locales. */
        fun sample(
            epochMs: Long = System.currentTimeMillis(),
            timeZone: TimeZone = TimeZone.getDefault(),
            displayLocale: Locale = Locale.getDefault(Locale.Category.DISPLAY),
            formatLocale: Locale = Locale.getDefault(Locale.Category.FORMAT),
        ): WallClockSnapshot = WallClockSnapshot(
            epochMs = epochMs.toDouble(),
            utcOffsetMinutes = offsetMinutes(timeZone, epochMs),
            timeZone = timeZone.id ?: "",
            locale = normalizeLanguageTag(displayLocale),
            formatLocale = normalizeLanguageTag(formatLocale),
        )
    }
}
