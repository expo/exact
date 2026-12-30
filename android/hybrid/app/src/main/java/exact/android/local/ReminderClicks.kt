@file:JvmName("ReminderClicks")

package exact.android

import android.content.Intent
import org.json.JSONObject

internal const val REMINDER_CLICKS = true

internal fun takeReminder(intent: Intent, restored: Boolean): String? {
    if (intent.component?.className != "exact.android.ReminderTap") return null
    val fields = intent.getStringArrayExtra("reminder") ?: return null
    intent.removeExtra("reminder")
    if (restored || intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) return null
    if (fields.size != 3) return null
    val (id, title, body) = fields
    return JSONObject()
        .put("id", id).put("title", title).put("body", body)
        .put("action", "").put("reply", "").put("data", "{}").toString()
}

internal fun ExactActivity.queueReminder(intent: Intent, restored: Boolean): Boolean {
    val event = takeReminder(intent, restored) ?: return false
    owner.execute {
        val h = sessionHandle
        if (h != 0L) {
            if (!activate(h, event, nowMs())) android.util.Log.w("Exact", "Refused notificationclick")
            drainOwner()
        }
    }
    return true
}

private external fun activate(handle: Long, event: String, now: Long): Boolean
