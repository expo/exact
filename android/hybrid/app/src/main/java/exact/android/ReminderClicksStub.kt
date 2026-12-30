package exact.android

import android.content.Intent

internal const val REMINDER_CLICKS = false

@Suppress("UNUSED_PARAMETER")
internal object ReminderClicks {
    fun matches(intent: Intent) = false
    fun deliver(intent: Intent, handle: Long, now: Long) = Unit
}
