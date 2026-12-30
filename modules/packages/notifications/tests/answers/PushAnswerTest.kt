package exact.android

import android.app.KeyguardManager
import android.app.Notification
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.Build
import com.google.firebase.messaging.RemoteMessage
import com.sun.net.httpserver.HttpServer
import exact.modules.exact_notifications.PushAnswerReceiver
import exact.modules.exact_notifications.PushService
import java.net.InetSocketAddress
import java.net.URL
import java.net.URLConnection
import java.net.URLStreamHandler
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit

/** What the app keeps with `exact:secrets`. */
private var login: String? = "nurse-7"

object KeptSecret {
    fun read(context: Context, name: String): String? {
        check(name == "session") { "read the secret $name" }
        return login
    }
}

/** One request that the service got. */
private class Seen(val login: String?, val type: String?, val body: String)

private val seen = mutableListOf<Seen>()

/** The status and the text of the next reply. A null status closes the connection without one. */
private var reply: Pair<Int?, String> = 204 to ""

/** The service sends one byte of a reply each second, so no single read is slow. */
private var drips = false

/** Runs while the service holds its reply. */
private var held: () -> Unit = {}

private const val UNCONFIRMED = "Your answer is not confirmed. Open the request to check."
private const val PAGE = "/requests/17"

private fun serve(): HttpServer {
    val server = HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0)
    server.executor = Executors.newCachedThreadPool { Thread(it).apply { isDaemon = true } }
    server.createContext("/") { exchange ->
        val headers = exchange.requestHeaders
        seen.add(Seen(headers.getFirst("authorization"), headers.getFirst("content-type"), exchange.requestBody.readBytes().decodeToString()))
        held()
        val (status, text) = reply
        if (status == 302) exchange.responseHeaders.add("location", "/elsewhere")
        val bytes = text.toByteArray()
        if (drips) {
            exchange.sendResponseHeaders(200, 12)
            runCatching {
                repeat(12) {
                    exchange.responseBody.write(' '.code)
                    exchange.responseBody.flush()
                    Thread.sleep(1000)
                }
            }
        } else if (status != null) {
            exchange.sendResponseHeaders(status, if (bytes.isEmpty()) -1 else bytes.size.toLong())
            runCatching { exchange.responseBody.write(bytes) }
        }
        exchange.close()
    }
    server.start()
    // The declared address reaches this server on whichever port was free.
    val local = URL("http://127.0.0.1:${server.address.port}/")
    URL.setURLStreamHandlerFactory { scheme ->
        if (scheme != "http") return@setURLStreamHandlerFactory null
        object : URLStreamHandler() {
            override fun openConnection(url: URL): URLConnection {
                check(url.toString() == "http://127.0.0.1:8787/answers") { "sent to $url" }
                return URL(local, url.path).openConnection()
            }
        }
    }
    return server
}

/** Shows the push, as Android does in a process that never had an activity. */
private fun push(change: Map<String, String?> = emptyMap()): PushService {
    val data = mapOf("title" to "Swap request", "body" to "Friday", "category" to "swap", "answer" to "17", "navigate" to PAGE, "tag" to "swap-17") + change
    val service = PushService().also { it.onCreate() }
    service.onMessageReceived(RemoteMessage("m", data.filterValues { it != null }.mapValues { it.value!! }))
    return service
}

private fun PushService.shown(): Notification = notifications.shown.getValue("swap-17")

private fun PushService.press(title: String) {
    val receiver = PushAnswerReceiver()
    receiver.onReceive(this, shown().actions.single { it.title == title }.press.intent)
    val pending = receiver.pending ?: return
    check(pending.done.await(8, TimeUnit.SECONDS)) { "Android stops the receiver before the notice" }
}

/** Presses Accept while the service answers with [answer], and gives the notice. */
private fun outcome(answer: Pair<Int?, String>, change: Map<String, String?> = emptyMap()): Notification? {
    reply = answer
    val service = push(change)
    service.press("Accept")
    return service.notifications.shown["swap-17"]
}

private fun Notification?.reads(title: String, body: String, case: String) {
    checkNotNull(this) { "$case: no notice" }
    check(this.title == title && this.body == body) { "$case: the notice reads ${this.title}: ${this.body}" }
    check(actions.isEmpty()) { "$case: the notice has buttons" }
    check(!alertsOnce) { "$case: the notice is silent" }
    check(tap.intent.data?.text == "https://localhost$PAGE") { "$case: a tap opens ${tap.intent.data}" }
}

fun main() {
    val server = serve()
    // The server's own thread would keep this process alive.
    try {
        presses()
    } finally {
        server.stop(0)
    }
}

private fun presses() {
    val service = push()
    check(service.shown().actions.map { it.title } == listOf("Accept", "Refuse"))
    check(service.shown().actions.all { it.needsUnlock }) { "a locked phone answers" }
    check(service.shown().actions.map { it.press.intent.identifier }.distinct().size == 2) { "both buttons send the same" }
    for (category in listOf(null, "other")) check(push(mapOf("category" to category)).shown().actions.isEmpty())

    reply = 200 to """{"title": "Accepted", "body": "Friday night is yours."}"""
    var during: Notification? = null
    held = { during = service.shown() }
    service.press("Accept")
    held = {}
    check(during!!.run { actions.isEmpty() && body == "Friday" && alertsOnce }) { "a second press is possible" }
    service.shown().reads("Accepted", "Friday night is yours.", "an answer")
    seen.single().run {
        check(body == """{"action":"accept","answer":"17"}""" && login == "Bearer nurse-7" && type == "application/json") { "sent $login $type $body" }
    }

    outcome(409 to """{"title": null, "body": "Someone else was faster."}""").reads("Swap request", "Someone else was faster.", "a refusal")
    check(outcome(204 to "") == null) { "an empty answer shows a notice" }
    for ((case, answer) in mapOf(
        "a failure" to (500 to """{"body": "Broken"}"""),
        "a redirect" to (302 to """{"body": "Elsewhere"}"""),
        "a page" to (200 to "<p>Hello"),
        "no text" to (200 to """{"body": ""}"""),
        "a long reply" to (200 to """{"body": "${"a".repeat(70_000)}"}"""),
        "a lost reply" to (null to ""),
    )) {
        seen.clear()
        outcome(answer).reads("Swap request", UNCONFIRMED, case)
        check(seen.size == 1) { "$case: ${seen.size} requests" }
    }
    drips = true
    val start = System.nanoTime()
    outcome(200 to """{"body": "Late"}""").reads("Swap request", UNCONFIRMED, "a slow reply")
    check(System.nanoTime() - start in 5_500_000_000..7_500_000_000) { "the deadline has moved" }
    drips = false

    seen.clear()
    for (kept in listOf(null, "")) {
        login = kept
        outcome(200 to """{"body": "Yours"}""").reads("Swap request", UNCONFIRMED, "no login")
    }
    login = "nurse-7"
    outcome(200 to """{"body": "Yours"}""", mapOf("answer" to null)).reads("Swap request", UNCONFIRMED, "no answer")
    check(seen.isEmpty()) { "sent ${seen.size} requests without a login or an answer" }

    // Android 12 sends a press after the unlock, a moment before the device counts as unlocked.
    val unlocked = push()
    unlocked.getSystemService(KeyguardManager::class.java).isDeviceLocked = true
    reply = 200 to """{"body": "Yours"}"""
    unlocked.press("Accept")
    check(seen.size == 1) { "a press after the unlock is lost" }
    seen.clear()

    // Android 11 has no option for a locked phone, so the receiver opens the page behind the lock.
    Build.VERSION.SDK_INT = 30
    val locked = push()
    check(locked.shown().actions.none { it.needsUnlock })
    locked.getSystemService(KeyguardManager::class.java).isDeviceLocked = true
    PendingIntent.sent.clear()
    locked.press("Accept")
    check(seen.isEmpty() && locked.shown().actions.size == 2) { "a locked phone answers" }
    check(PendingIntent.sent.single().data?.text == "https://localhost$PAGE")
    Build.VERSION.SDK_INT = 33

    // An open page reads the message without the answer.
    val open = PushService().also { it.onCreate() }
    var heard = ""
    val page = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) { heard = intent.getStringArrayExtra("exact.push.ARRIVED")!![3] }
    }
    open.registerReceiver(page, IntentFilter("exact.push.ARRIVED"), null, null, 0)
    open.onMessageReceived(RemoteMessage("e", mapOf("title" to "Swap", "category" to "swap", "answer" to "17")))
    check("swap" in heard && "answer" !in heard) { "app code reads $heard" }
}
