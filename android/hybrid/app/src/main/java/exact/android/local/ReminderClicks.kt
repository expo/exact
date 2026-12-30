package exact.android

import android.content.Intent
import org.json.JSONObject

internal const val REMINDER_CLICKS = true

internal object ReminderClicks {
    fun matches(intent: Intent) = intent.component?.className == "exact.android.ReminderTap" &&
        intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY == 0

    fun deliver(intent: Intent, handle: Long, now: Long) {
        if (!matches(intent)) return
        val (id, title, body) = intent.getStringArrayExtra("reminder") ?: return
        val event = JSONObject()
            .put("id", id).put("title", title).put("body", body)
            .put("action", "").put("reply", "").put("data", "{}")
        if (!activate(handle, event.toString(), now)) android.util.Log.w("Exact", "Refused notificationclick")
    }

    private external fun activate(handle: Long, event: String, now: Long): Boolean
}
