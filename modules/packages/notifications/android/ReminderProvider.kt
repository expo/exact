package exact.modules.exact_notifications

import android.Manifest.permission.POST_NOTIFICATIONS
import android.app.Activity
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Intent
import android.net.Uri
import android.os.Build
import exact.android.ExactModuleContext
import kotlin.coroutines.Continuation
import kotlin.coroutines.resume
import kotlin.coroutines.suspendCoroutine

private const val CHANNEL = "default"

/** A channel in the app's `host.android.notificationChannels`. `sound` names a raw resource. */
internal class ReminderChannel(val id: String, val name: String, val importance: Int, val sound: String? = null)

/** Posts the reminders of one session. */
internal class ReminderProvider(private val declared: List<ReminderChannel> = emptyList()) : AutoCloseable {
    // Reminders without a destination leave the screen with the activity that posted them. The value
    // is the group that a summary stands for.
    private val undirected = HashMap<String, String?>()

    // The newest call for each reminder. An older one that waited for the permission posts nothing.
    private val newest = HashMap<String, Any>()

    // The calls that wait while the permission dialog is open.
    private var waiting: ArrayList<Continuation<Boolean>>? = null
    private var owner: Activity? = null
    private var closed = false

    suspend fun scheduleLocal(
        context: ExactModuleContext,
        id: String,
        title: String,
        body: String?,
        tapUrl: String?,
        channelId: String?,
        group: String?,
        groupSummary: Boolean?,
        requestPermission: Boolean?,
    ) {
        require(id.isNotBlank()) { "Use a reminder id that is not blank" }
        require(tapUrl?.startsWith("/") != false) { "Use a path of the app for tapUrl" }
        require(group?.isNotBlank() != false) { "Use a group that is not blank" }
        require(group != null || groupSummary == null) { "Pass the group of this summary" }
        val channel = channelId ?: CHANNEL
        val own = declared.any { it.id == channel }
        require(own || channel == CHANNEL) { "Declare the channel $channel in app.json" }
        val activity = checkNotNull(context.androidContext) as Activity
        val manager = activity.getSystemService(NotificationManager::class.java)
        val tag = tag(id)
        val turn = Any()
        synchronized(undirected) { newest[tag] = turn }
        if (Build.VERSION.SDK_INT >= 33 && !manager.areNotificationsEnabled()) permit(context, requestPermission == true)
        // Android keeps the importance and the sound of a channel that exists.
        manager.createNotificationChannels(declared.map { it.build(activity) })
        if (!own) {
            val name = activity.applicationInfo.loadLabel(activity.packageManager)
            manager.createNotificationChannel(NotificationChannel(CHANNEL, name, NotificationManager.IMPORTANCE_DEFAULT))
        }
        // Android drops a post that the person turned off, without an error.
        check(manager.areNotificationsEnabled()) { "Allow notifications for this app in Settings" }
        check(manager.getNotificationChannel(channel).importance != NotificationManager.IMPORTANCE_NONE) {
            "Allow the channel $channel of this app in Settings"
        }
        val post = Notification.Builder(activity, channel)
            .setSmallIcon(android.R.drawable.ic_popup_reminder)
            .setContentTitle(title)
            .setContentText(body)
            .setStyle(Notification.BigTextStyle().bigText(body))
            .setContentIntent(tap(activity, tag, tapUrl))
            .setAutoCancel(true)
            .setGroup(group)
            .setGroupSummary(groupSummary == true)
            // An app posts the summary beside a new reminder. Only the reminder makes a sound.
            .setGroupAlertBehavior(if (groupSummary == true) Notification.GROUP_ALERT_CHILDREN else Notification.GROUP_ALERT_ALL)
            .build()
        synchronized(undirected) {
            check(!closed) { "The session has closed" }
            if (!newest.remove(tag, turn)) return
            owner = activity
            if (tapUrl == null) undirected[tag] = group.takeIf { groupSummary == true } else undirected.remove(tag)
            manager.notify(tag, 0, post)
        }
    }

    /** One dialog answers every call that is made while it is open, such as those for a group. */
    private suspend fun permit(context: ExactModuleContext, ask: Boolean) {
        val calls = ArrayList<Continuation<Boolean>>()
        val open = synchronized(undirected) { waiting.also { if (it == null && ask) waiting = calls } }
        if (open != null) {
            val answered = suspendCoroutine { call ->
                if (!synchronized(undirected) { waiting === open && open.add(call) }) call.resume(false)
            }
            if (!answered) permit(context, ask)
        } else if (ask) {
            fun release(answered: Boolean) {
                val held = synchronized(undirected) {
                    if (waiting === calls) waiting = null
                    calls.toList().also { calls.clear() }
                }
                for (call in held) call.resume(answered)
            }
            // A call that retires can lose its request.
            context.onStop { release(false) }
            // The host refuses a request that no press started.
            release(runCatching { context.requestPermission(POST_NOTIFICATIONS) }.isSuccess)
        }
    }

    /** Removes a reminder that this run of the app or an earlier one posted. */
    suspend fun cancelLocal(context: ExactModuleContext, id: String) {
        val activity = checkNotNull(context.androidContext) as Activity
        synchronized(undirected) {
            newest.remove(tag(id))
            undirected.remove(tag(id))
            activity.getSystemService(NotificationManager::class.java).cancel(tag(id), 0)
        }
    }

    private fun tag(id: String) = "exact.reminder.$id"

    private fun ReminderChannel.build(activity: Activity) = NotificationChannel(id, name, importance).also {
        if (sound != null) {
            it.setSound(Uri.parse("android.resource://${activity.packageName}/raw/$sound"), Notification.AUDIO_ATTRIBUTES_DEFAULT)
        }
    }

    /** A tap opens the running app or starts it. A path arrives as a link does. */
    private fun tap(activity: Activity, tag: String, path: String?): PendingIntent {
        val open = checkNotNull(activity.packageManager.getLaunchIntentForPackage(activity.packageName))
        if (path != null) open.setAction(Intent.ACTION_VIEW).setData(Uri.parse("https://localhost$path"))
        // Reach the open activity instead of starting a second one above it.
        open.addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
        // Two reminders with one path keep their own pending intents.
        open.setIdentifier(tag)
        return PendingIntent.getActivity(activity, 0, open, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
    }

    override fun close() {
        synchronized(undirected) {
            closed = true
            // The system can recreate an activity that has not finished.
            val activity = owner?.takeIf { it.isFinishing } ?: return
            val manager = activity.getSystemService(NotificationManager::class.java)
            val shown = manager.activeNotifications
            for ((tag, group) in undirected) {
                // Android removes the whole group with its summary, also a reminder that has a destination.
                val stays = group != null && shown.any { it.notification.group == group && it.tag !in undirected }
                if (!stays) manager.cancel(tag, 0)
            }
        }
    }
}
