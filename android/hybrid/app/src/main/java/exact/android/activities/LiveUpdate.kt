package exact.android

import android.Manifest
import android.app.Activity
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import java.util.UUID
import kotlin.math.roundToInt
import org.json.JSONArray
import org.json.JSONObject

internal const val LIVE_UPDATES = true
internal typealias LiveUpdateSlot = LiveUpdates

/** `name` is null for the app's name. `sound` names a raw resource. */
internal class LiveChannel(val id: String, val name: String?, val importance: Int, val sound: String? = null)

/**
 * A live activity of app.json. The parts after `label` name fields of the state. `path` has the
 * parts of the path that a tap opens: a text, or the name of a field.
 */
internal class LiveUpdate(
    val kind: String, val state: String, val channel: LiveChannel, val label: String?,
    val title: String?, val text: String?, val progress: String?, val chip: String?, val time: String?,
    val public: Boolean, val path: List<Pair<String, Boolean>>,
)

internal object LiveUpdateNative {
    /** A JSON row for each send, or null. */
    @JvmStatic external fun take(handle: Long): String?
    @JvmStatic external fun answer(handle: Long, nowMs: Long, ticket: Long, done: Boolean, text: String): Boolean
    @JvmStatic external fun running(handle: Long, nowMs: Long, json: String): Boolean
}

private const val TAG = "exact.activity."
private const val KIND = "exact.kind"
private const val STATE = "exact.state"
private const val UNTIL = "exact.until"
private const val ENDED = "exact.ended"
private const val STARTED = "exact.started"
private const val ID = "id"
private const val GONE = "gone"
/** Below the codes that `ExactPresentationGate` gives out. */
private const val ASK = 0x3C55
private const val WHOLE = 1000
/** ActivityKit's limit, so that a state runs on both. */
private const val STATE_BYTES = 4096
private val NO_SEGMENT = setOf("", ".", "..")
/** How long Android may take to list a notification that it has accepted. */
private const val SETTLE_MS = 2_000L

internal fun liveUpdateHost(
    activity: ExactActivity, owner: OwnerGate, handleProvider: () -> Long, elapsedMs: () -> Long, onChanged: () -> Unit,
): LiveUpdateSlot = LiveUpdates(activity, { owner.post(it) }, handleProvider, elapsedMs, onChanged)

/**
 * Shows the live activities as ongoing notifications (LLP 1126.001 WP12). The notifications that
 * Android lists are the record of what runs, so it outlives the process. Runs on the owner thread.
 */
internal class LiveUpdates(
    private val activity: Activity,
    private val post: (Runnable) -> Unit,
    private val handleProvider: () -> Long,
    private val elapsedMs: () -> Long,
    private val onChanged: () -> Unit,
) {
    /** From `until`, unless it is 0, the state is stale, or the ended activity leaves. */
    private class Row(val id: String, val kind: String, val state: String, val until: Long, val ended: Boolean, val started: Long)

    /** Read late, because an activity's field creates this object before the activity has a context. */
    private val manager get() = activity.getSystemService(NotificationManager::class.java)
    private val timer = Handler(Looper.getMainLooper())
    private val changed get() = "${activity.packageName}.LIVE_UPDATE"
    private var receiver: BroadcastReceiver? = null
    /** The rows of the last posts, each with the time from which Android's own list decides. */
    private val posted = HashMap<String, Pair<Row, Long>>()
    private val gone = HashSet<String>()
    /** The starts that wait while Android asks the person. */
    private var asking: ArrayList<JSONArray>? = null

    fun open(handle: Long) {
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) {
                val id = intent.getStringExtra(ID)
                post(Runnable {
                    if (id != null && intent.getBooleanExtra(GONE, false)) forget(id)
                    publish()
                })
            }
        }
        if (Build.VERSION.SDK_INT >= 33) {
            activity.registerReceiver(receiver, IntentFilter(changed), Context.RECEIVER_NOT_EXPORTED)
        } else {
            // Another app can only make this one read its notifications again.
            @Suppress("UnspecifiedRegisterReceiverFlag")
            activity.registerReceiver(receiver, IntentFilter(changed))
        }
        this.receiver = receiver
        send(handle)
    }

    /** Reads what the person did while the app was not in front. */
    fun refresh() = post(Runnable { publish() })

    fun retire() {
        timer.removeCallbacksAndMessages(null)
        receiver?.let { activity.unregisterReceiver(it) }
        receiver = null
    }

    fun drain(handle: Long) {
        val sends = JSONArray(LiveUpdateNative.take(handle) ?: return)
        for (i in 0 until sends.length()) {
            val send = sends.getJSONArray(i)
            run(handle, send, true)
        }
        send(handle)
        post(Runnable { if (handleProvider() == handle) onChanged() })
    }

    fun permissionResult(code: Int): Boolean {
        if (code != ASK) return false
        post(Runnable {
            val starts = asking ?: return@Runnable
            asking = null
            val handle = handleProvider()
            if (handle == 0L) return@Runnable
            for (send in starts) run(handle, send, false)
            send(handle)
            onChanged()
        })
        return true
    }

    /** Whether the start now waits for the person's answer. Android answers a repeated request itself. */
    private fun ask(send: JSONArray): Boolean {
        asking?.let { return it.add(send) }
        if (Build.VERSION.SDK_INT < 33) return false
        asking = arrayListOf(send)
        activity.runOnUiThread { activity.requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), ASK) }
        return true
    }

    private fun run(handle: Long, send: JSONArray, asks: Boolean) {
        var done = false
        val answer = try {
            perform(send, asks).also { done = true } ?: return
        } catch (refused: Refused) {
            refused.code
        }
        LiveUpdateNative.answer(handle, elapsedMs(), send.getString(0).toLong(), done, answer)
    }

    private class Refused(val code: String) : Exception(code)

    /** Returns the activity's id, or null for a start that waits for the person's answer. */
    private fun perform(send: JSONArray, asks: Boolean): String? {
        val operation = send.getString(1)
        if (operation == "encoding") throw Refused("encoding")
        val target = send.getString(3)
        val row = if (operation == "startActivity") null else rows().find { it.id == target } ?: throw Refused("unknown")
        val shown = liveUpdates.find { it.kind == (row?.kind ?: target) } ?: throw Refused("unknown")
        if (shown.state != send.getString(2)) throw Refused("encoding")
        val state = send.getJSONObject(4)
        val text = state.toString()
        if (text.encodeToByteArray().size > STATE_BYTES) throw Refused("size")
        val now = System.currentTimeMillis()
        if (row == null) {
            if (asks && !manager.areNotificationsEnabled() && ask(send)) return null
            val id = UUID.randomUUID().toString()
            show(shown, Row(id, shown.kind, text, 0, false, now), state, null)
            return id
        }
        val alert = send.opt(5)
        if (operation == "endActivity") {
            val until = (alert as? Number)?.toLong() ?: 0L
            if (until > now) {
                show(shown, Row(row.id, row.kind, text, until, true, row.started), state, null)
            } else {
                manager.cancel(TAG + row.id, 0)
                forget(row.id)
                tell(row.id, true)
            }
            return row.id
        }
        if (row.ended) throw Refused("unknown")
        val stale = (send.opt(6) as? Number)?.toLong() ?: 0L
        show(shown, Row(row.id, row.kind, text, stale, false, row.started), state, alert as? String)
        return row.id
    }

    private fun forget(id: String) {
        posted.remove(id)
        gone.add(id)
    }

    private fun show(shown: LiveUpdate, row: Row, state: JSONObject, alert: String?) {
        val channel = shown.channel
        manager.createNotificationChannel(NotificationChannel(channel.id, channel.name ?: appName(), channel.importance).also {
            if (channel.sound != null) {
                it.setSound(Uri.parse("android.resource://${activity.packageName}/raw/${channel.sound}"), Notification.AUDIO_ATTRIBUTES_DEFAULT)
            }
        })
        // Android drops a post that the person turned off, without an error.
        if (!manager.areNotificationsEnabled() ||
            manager.getNotificationChannel(channel.id).importance == NotificationManager.IMPORTANCE_NONE
        ) throw Refused("denied")
        manager.notify(TAG + row.id, 0, notification(shown, row, state, alert))
        posted[row.id] = row to elapsedMs() + SETTLE_MS
        tell(row.id, false)
    }

    private fun appName(): CharSequence = activity.applicationInfo.loadLabel(activity.packageManager)

    private fun notification(shown: LiveUpdate, row: Row, state: JSONObject, alert: String?): Notification {
        fun text(field: String?) = field?.let { state.opt(it) as? String }?.takeIf { it.isNotBlank() }
        fun number(field: String?) = field?.let { state.opt(it) as? Number }?.toDouble()
        val label = shown.label ?: appName()
        val note = Notification.Builder(activity, shown.channel.id)
            .setSmallIcon(liveUpdateIcon(activity))
            .setContentTitle(text(shown.title) ?: label)
            .setContentText(text(shown.text))
            .setOngoing(!row.ended)
            // Only an update with an alert makes the sound of the channel again.
            .setOnlyAlertOnce(alert == null)
            .setTicker(alert)
            .setContentIntent(tap(row.id, shown.path, state))
            .setDeleteIntent(removal(row.id))
            .addExtras(Bundle().apply {
                putString(KIND, row.kind)
                putString(STATE, row.state)
                putLong(UNTIL, row.until)
                putBoolean(ENDED, row.ended)
                putLong(STARTED, row.started)
            })
        // Android ignores a timeout that is not positive.
        if (row.ended) note.setTimeoutAfter((row.until - System.currentTimeMillis()).coerceAtLeast(1))
        number(shown.time)?.let { note.setWhen(it.toLong()).setShowWhen(true) }
        val progress = number(shown.progress)?.let { (it.coerceIn(0.0, 1.0) * WHOLE).roundToInt() }
        if (progress != null) note.setCategory(Notification.CATEGORY_PROGRESS)
        if (Build.VERSION.SDK_INT >= 36) {
            if (progress != null) {
                val whole = Notification.ProgressStyle.Segment(WHOLE)
                note.setStyle(Notification.ProgressStyle().setProgressSegments(listOf(whole)).setProgress(progress))
            }
            text(shown.chip)?.let { note.setShortCriticalText(it) }
            // Notification.EXTRA_REQUEST_PROMOTED_ONGOING, which the SDK of Android 16 does not name.
            if (!row.ended) note.addExtras(Bundle().apply { putBoolean("android.requestPromotedOngoing", true) })
        } else if (progress != null) {
            note.setProgress(WHOLE, progress, false)
        }
        if (shown.public) return note.setVisibility(Notification.VISIBILITY_PUBLIC).build()
        val locked = Notification.Builder(activity, shown.channel.id)
            .setSmallIcon(liveUpdateIcon(activity))
            .setContentTitle(label)
            .build()
        return note.setVisibility(Notification.VISIBILITY_PRIVATE).setPublicVersion(locked).build()
    }

    /** A path arrives as a link does. */
    private fun tap(id: String, parts: List<Pair<String, Boolean>>, state: JSONObject): PendingIntent {
        val open = checkNotNull(activity.packageManager.getLaunchIntentForPackage(activity.packageName))
        val values = parts.map { (part, field) -> if (field) state.opt(part) as? String ?: "" else part }
        // No location has an empty or a dot-only segment.
        if (values.isNotEmpty() && values.none { it in NO_SEGMENT }) {
            val path = parts.indices.joinToString("") { if (parts[it].second) Uri.encode(values[it]) else values[it] }
            open.setAction(Intent.ACTION_VIEW).setData(Uri.parse("https://localhost$path"))
        }
        // Reach the open activity instead of starting a second one above it.
        open.addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
        // Two activities with one path keep their own pending intents.
        open.setIdentifier(TAG + id)
        return PendingIntent.getActivity(activity, 0, open, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
    }

    private fun message(id: String, gone: Boolean) =
        Intent(changed).setPackage(activity.packageName).putExtra(ID, id).putExtra(GONE, gone)

    /** Android sends it when the person swipes the notification away. */
    private fun removal(id: String): PendingIntent = PendingIntent.getBroadcast(
        activity, 0, message(id, true).setIdentifier(TAG + id), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
    )

    /** Each session of the app reads what runs again. */
    private fun tell(id: String, gone: Boolean) = activity.sendBroadcast(message(id, gone))

    private fun rows(): List<Row> {
        val rows = HashMap<String, Row>()
        for (shown in manager.activeNotifications) {
            val id = shown.tag?.takeIf { it.startsWith(TAG) }?.removePrefix(TAG) ?: continue
            val extras = shown.notification.extras
            rows[id] = Row(
                id, extras.getString(KIND) ?: continue, extras.getString(STATE) ?: continue,
                extras.getLong(UNTIL), extras.getBoolean(ENDED), extras.getLong(STARTED),
            )
        }
        val now = elapsedMs()
        posted.values.removeAll { (_, until) -> until <= now }
        for ((id, post) in posted) rows[id] = post.first
        val time = System.currentTimeMillis()
        return rows.values.filter { it.id !in gone && !(it.ended && it.until <= time) }.sortedWith(compareBy({ it.started }, { it.id }))
    }

    private fun publish() {
        val handle = handleProvider()
        if (receiver != null && handle != 0L && send(handle)) onChanged()
    }

    private fun send(handle: Long): Boolean {
        val now = System.currentTimeMillis()
        val all = JSONArray()
        val rows = rows()
        for (row in rows) {
            val phase = if (row.ended) "ended" else if (row.until in 1..now) "stale" else "active"
            all.put(JSONObject().put("id", row.id).put("kind", row.kind).put("state", row.state)
                .put("activityState", phase).put("token", JSONObject.NULL))
        }
        timer.removeCallbacksAndMessages(null)
        rows.filter { it.until > now }.minOfOrNull { it.until }?.let {
            timer.postDelayed({ refresh() }, it - now)
        }
        val json = JSONObject().put("activities", all).put("frequentPushesEnabled", false)
            .put("pushToStartActivities", JSONArray()).put("pushToStartToken", JSONObject.NULL)
        return LiveUpdateNative.running(handle, elapsedMs(), json.toString())
    }
}
