package exact.modules.exact_notifications

import android.app.KeyguardManager
import android.app.Notification
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.Build
import java.net.HttpURLConnection
import java.net.URL
import java.util.concurrent.FutureTask
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread
import org.json.JSONObject

private const val PRESSED = "exact.push.PRESSED"

/** Android stops a receiver after 10 seconds, and the process may have to start first. */
private const val SECONDS = 6L

/** The largest reply in bytes. */
private const val LIMIT = 64 shl 10

/** Adds the buttons of the message's `category`. [shown] is its tag, channel, title, body and path. */
internal fun pushButtons(context: Context, post: Notification.Builder, data: Map<String, String>, shown: Array<String?>) {
    val row = JSONObject(PUSH_ANSWERS).optJSONObject(data["category"].orEmpty()) ?: return
    val buttons = row.getJSONArray("buttons")
    for (index in 0 until buttons.length()) {
        val button = buttons.getJSONObject(index)
        val id = button.getString("id")
        val press = Intent(context, PushAnswerReceiver::class.java).addFlags(Intent.FLAG_RECEIVER_FOREGROUND)
            .setIdentifier("$id ${shown[0]}").putExtra(PRESSED, arrayOf(row.toString(), id, data["answer"], *shown))
        val flags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        val action = Notification.Action.Builder(null, button.getString("title"), PendingIntent.getBroadcast(context, 0, press, flags))
        if (Build.VERSION.SDK_INT >= 31) action.setAuthenticationRequired(true)
        post.addAction(action.build())
    }
}

/** Answers a press. Android starts it without the app's activity, and no app code runs. */
class PushAnswerReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val pressed = checkNotNull(intent.getStringArrayExtra(PRESSED))
        val (row, action, answer) = pressed
        val (tag, channel, title, body, path) = pressed.drop(3)
        // Before Android 12 a button also works on a locked phone, so its page opens behind the lock. Later versions
        // send the press after the unlock, while `isDeviceLocked` can still be true.
        val locked = Build.VERSION.SDK_INT < 31 && context.getSystemService(KeyguardManager::class.java).isDeviceLocked
        if (locked) return tap(context, tag!!, path).send()
        val manager = context.getSystemService(NotificationManager::class.java)
        fun post(title: String?, body: String?) = note(context, channel!!, tag!!, title!!, body, path)
        // The buttons go at once, so that nobody presses twice.
        manager.notify(tag, 0, post(title, body).setOnlyAlertOnce(true).build())
        val pending = goAsync()
        thread {
            val reply = reply(context, JSONObject(row!!), action!!, answer)
            if (reply == null) manager.cancel(tag, 0) else manager.notify(tag, 0, post(reply.first ?: title, reply.second).build())
            pending.finish()
        }
    }
}

/**
 * The title and the text that the person reads, or null when the server has nothing to say. A lost reply does not
 * mean that the server refused, so any other outcome is `unconfirmed`.
 */
private fun reply(context: Context, row: JSONObject, action: String, answer: String?): Pair<String?, String>? {
    val exchange = FutureTask { send(context, row, JSONObject().put("action", action).put("answer", checkNotNull(answer))) }
    thread(block = exchange::run)
    return try {
        val (status, text) = exchange.get(SECONDS, TimeUnit.SECONDS)
        if (status == 204) return null
        check(status in 200..299 || status in 400..499)
        val reply = JSONObject(text)
        reply.opt("title") as? String to (reply.opt("body") as String).also { check(it.isNotEmpty()) }
    } catch (_: Exception) {
        null to row.getString("unconfirmed")
    }
}

private fun send(context: Context, row: JSONObject, answer: JSONObject): Pair<Int, String> {
    val connection = URL(row.getString("url")).openConnection() as HttpURLConnection
    connection.requestMethod = "POST"
    connection.doOutput = true
    connection.instanceFollowRedirects = false
    connection.connectTimeout = SECONDS.toInt() * 1000
    connection.readTimeout = SECONDS.toInt() * 1000
    connection.setRequestProperty("content-type", "application/json")
    val headers = row.optJSONArray("headers")
    for (index in 0 until (headers?.length() ?: 0)) {
        val header = headers!!.getJSONObject(index)
        val value = header.getString("value").replace(Regex("\\{secret:([^}]*)\\}")) { named ->
            checkNotNull(kept(context, named.groupValues[1])?.ifEmpty { null })
        }
        connection.setRequestProperty(header.getString("name"), value)
    }
    val body = answer.toString().toByteArray()
    // Android sends a body again after a broken connection, unless its length is fixed.
    connection.setFixedLengthStreamingMode(body.size)
    connection.outputStream.use { it.write(body) }
    val status = connection.responseCode
    val stream = (if (status < 400) connection.inputStream else connection.errorStream) ?: return status to ""
    return status to stream.buffered().use { it.iterator().asSequence().take(LIMIT).toList().toByteArray().decodeToString() }
}
