package exact.android

import android.app.Activity
import android.app.Notification
import android.app.PendingIntent
import android.os.Build
import android.os.Handler

/** Stands for the engine: it holds the sends, the answers and the last `exactActivities()`. */
internal object LiveUpdateNative {
    var sends: String? = null
    val answers = mutableListOf<Pair<Boolean, String>>()
    var running = ""

    @JvmStatic fun take(handle: Long): String? = sends.also { sends = null }
    @JvmStatic fun answer(handle: Long, nowMs: Long, ticket: Long, done: Boolean, text: String): Boolean = answers.add(done to text)
    @JvmStatic fun running(handle: Long, nowMs: Long, json: String): Boolean = (json != running).also { running = json }
}

private const val PERMISSION = "android.permission.POST_NOTIFICATIONS"

private class Phone(sdk: Int, val activity: Activity = Activity()) {
    var now = 0L
    val manager = activity.notifications
    val host = LiveUpdates(activity, { it.run() }, { 1L }, { now }) {}

    init {
        Build.VERSION.SDK_INT = sdk
        activity.attached = true
        host.open(1L)
    }

    /** One send, and its answer when it does not wait. */
    fun send(name: String, target: String, state: String, more: String = "", type: String = "DeliveryState"): Pair<Boolean, String>? {
        LiveUpdateNative.answers.clear()
        LiveUpdateNative.sends = """[["9","$name","$type","$target",$state$more]]"""
        host.drain(1L)
        return LiveUpdateNative.answers.singleOrNull()
    }

    fun start(): String = send("startActivity", "delivery", state()).let { checkNotNull(it); check(it.first) { it }; it.second }
    fun note(id: String): Notification = manager.shown.getValue("exact.activity.$id")
    fun swipe(id: String) {
        manager.settle()
        val gone = manager.shown.remove("exact.activity.$id")!!
        activity.sendBroadcast((gone.parts["delete"] as PendingIntent).intent)
    }
}

private fun state(done: Double = 0.25, place: String = "\"Kitchen\"", order: String = "7") =
    """{"place":$place,"status":"On its way","done":$done,"short":"8 min","eta":1766490000000.0,"order":"$order"}"""

private fun same(found: Any?, wanted: Any?) = check(found == wanted) { "$found, not $wanted" }

private fun partsOf(sdk: Int) {
    val phone = Phone(sdk)
    val id = phone.start()
    phone.manager.settle()
    val note = phone.note(id)
    val parts = note.parts
    same(listOf(parts["title"], parts["text"], parts["when"]), listOf("Kitchen", "On its way", 1766490000000))
    same(listOf(parts["channel"], parts["category"], note.ongoing, parts["icon"]), listOf("deliveries", "progress", true, 7))
    same(phone.manager.channels.getValue("deliveries").sound?.text, "android.resource://dev.exact.delivery/raw/exact_sound_1")
    same((parts["tap"] as PendingIntent).intent.data?.text, "https://localhost/orders/7")
    val style = parts["style"] as Notification.ProgressStyle?
    if (sdk >= 36) {
        same(listOf(style?.whole, style?.progress, parts["chip"], parts["bar"]), listOf(1000, 250, "8 min", null))
        same(note.extras.values["android.requestPromotedOngoing"], true)
    } else {
        same(listOf(style, parts["bar"], parts["chip"]), listOf(null, 1000 to 250, null))
        check("android.requestPromotedOngoing" !in note.extras.values)
    }
    // A locked phone shows the title of app.json, and nothing of the state.
    same(parts["visibility"], Notification.VISIBILITY_PRIVATE)
    val locked = parts["locked"] as Notification
    same(listOf(locked.parts["title"], locked.parts["text"], locked.extras.values.size), listOf("Delivery", null, 0))
    check(""""id":"$id","kind":"delivery"""" in LiveUpdateNative.running)
    check(""""activityState":"active"""" in LiveUpdateNative.running)

    same(phone.send("updateActivity", id, state(7.0, "null"), ""","Near",null"""), true to id)
    phone.manager.settle()
    val next = phone.note(id).parts
    // An absent text gives the title of app.json, and never the word null.
    same(listOf(next["title"], next["quiet"], next["ticker"]), listOf("Delivery", false, "Near"))
    same(if (sdk >= 36) (next["style"] as Notification.ProgressStyle).progress else (next["bar"] as Pair<*, *>).second, 1000)
    same(phone.send("updateActivity", id, state()), true to id)
    phone.manager.settle()
    same(phone.note(id).parts["quiet"], true)
    same(phone.manager.shown.size, 1)
    for ((order, path) in listOf("a/b c" to "https://localhost/orders/a%2Fb%20c", "" to null, ".." to null)) {
        same(phone.send("updateActivity", id, state(order = order)), true to id)
        phone.manager.settle()
        same((phone.note(id).parts["tap"] as PendingIntent).intent.data?.text, path)
    }
}

private fun aSwipeEndsTheActivity() {
    val phone = Phone(36)
    val id = phone.start()
    // At once, before Android's list decides.
    phone.swipe(id)
    check(id !in LiveUpdateNative.running) { LiveUpdateNative.running }
    val posts = phone.manager.posts
    same(phone.send("updateActivity", id, state()), false to "unknown")
    same(phone.send("endActivity", id, state(), ""","immediate""""), false to "unknown")
    same(phone.manager.posts, posts)
    check(phone.manager.shown.isEmpty())

    // Swiped while no session of the app was open to hear of it.
    val other = phone.start()
    phone.manager.settle()
    phone.manager.shown.clear()
    phone.now += 5_000
    same(phone.send("updateActivity", other, state()), false to "unknown")
    check(phone.manager.shown.isEmpty() && other !in LiveUpdateNative.running)
}

private fun anActivityOutlivesTheSession() {
    val phone = Phone(36)
    val id = phone.start()
    phone.manager.settle()
    phone.host.retire()
    check(phone.activity.receivers.isEmpty())
    LiveUpdateNative.running = ""
    val next = Phone(36, phone.activity)
    check(""""id":"$id"""" in LiveUpdateNative.running) { LiveUpdateNative.running }
    same(next.send("updateActivity", id, state(0.5)), true to id)
    check("""\"done\":0.5""" in LiveUpdateNative.running) { LiveUpdateNative.running }
    // Another session in the same process hears of the end at once.
    val before = LiveUpdateNative.running
    same(next.send("endActivity", id, state(), ""","default""""), true to id)
    check(before != LiveUpdateNative.running && id !in LiveUpdateNative.running)
    next.manager.settle()
    check(next.manager.shown.isEmpty())
}

private fun anEndCanLeaveTheLastState() {
    val phone = Phone(36)
    val id = phone.start()
    val until = System.currentTimeMillis() + 60_000
    same(phone.send("endActivity", id, state(1.0), ",$until"), true to id)
    phone.manager.settle()
    val note = phone.note(id)
    check(!note.ongoing && note.parts["timeout"] as Long in 1..60_000)
    check("android.requestPromotedOngoing" !in note.extras.values)
    check(""""activityState":"ended"""" in LiveUpdateNative.running)
    same(phone.send("updateActivity", id, state()), false to "unknown")
    same(phone.send("endActivity", id, state(), ",5"), true to id)
    phone.manager.settle()
    check(phone.manager.shown.isEmpty() && id !in LiveUpdateNative.running)

    // The time passes before the post. Android ignores a timeout that is not positive.
    val late = phone.start()
    phone.manager.channelMs = 600
    same(phone.send("endActivity", late, state(), ",${System.currentTimeMillis() + 300}"), true to late)
    phone.manager.settle()
    same(phone.note(late).parts["timeout"], 1L)
}

private fun aStaleDateIsPublishedWhenItPasses() {
    val phone = Phone(36)
    val id = phone.start()
    val at = System.currentTimeMillis()
    same(phone.send("updateActivity", id, state(), ",null,${at + 60_000}"), true to id)
    check(Handler.due != null && """"activityState":"active"""" in LiveUpdateNative.running)
    same(phone.send("updateActivity", id, state(), ",null,${at - 1}"), true to id)
    check(Handler.due == null && """"activityState":"stale"""" in LiveUpdateNative.running)
}

private fun aRefusalHasItsCode() {
    val phone = Phone(36)
    same(phone.send("startActivity", "other", state()), false to "unknown")
    same(phone.send("startActivity", "delivery", state(), type = "Plain"), false to "encoding")
    val long = "\"" + "é".repeat(2048) + "\""
    same(phone.send("startActivity", "delivery", state(place = long)), false to "size")
    LiveUpdateNative.sends = """[["9","encoding"]]"""
    LiveUpdateNative.answers.clear()
    phone.host.drain(1L)
    same(LiveUpdateNative.answers.single(), false to "encoding")
    same(phone.manager.posts, 0)
    // Without a mapping, the title is the app's name.
    val (done, id) = phone.send("startActivity", "plain", "{}", type = "Plain")!!
    phone.manager.settle()
    val parts = phone.note(id).parts
    same(listOf(done, parts["title"], parts["bar"], parts["style"], parts["visibility"]), listOf(true, "Kitchen Post", null, null, 1))
    same((parts["tap"] as PendingIntent).intent.data, null)
    same(phone.manager.channels.getValue("exact.activity.plain").name, "Kitchen Post")
    phone.manager.channels.getValue("deliveries".also { phone.start() }).importance = 0
    same(phone.send("startActivity", "delivery", state()), false to "denied")
}

private fun aStartWaitsForThePermission() {
    for (allowed in listOf(true, false)) {
        val phone = Phone(33)
        phone.manager.enabled = false
        // The person is not asked for a start that cannot run.
        same(phone.send("startActivity", "other", state()), false to "unknown")
        same(phone.send("startActivity", "delivery", state(), type = "Plain"), false to "encoding")
        check(phone.activity.asked.isEmpty())
        same(phone.send("startActivity", "delivery", state()), null)
        same(phone.send("startActivity", "delivery", state()), null)
        val (name, code) = phone.activity.asked.single()
        same(name, PERMISSION)
        phone.manager.enabled = allowed
        check(!phone.host.permissionResult(code + 1) && phone.host.permissionResult(code))
        same(LiveUpdateNative.answers.map { it.first }, listOf(allowed, allowed))
        if (!allowed) same(LiveUpdateNative.answers.last().second, "denied")
        phone.manager.settle()
        same(phone.manager.shown.size, if (allowed) 2 else 0)
    }
    // Before Android 13 there is nothing to ask.
    val old = Phone(31)
    old.manager.enabled = false
    same(old.send("startActivity", "delivery", state()), false to "denied")
    check(old.activity.asked.isEmpty())
}

fun main() {
    partsOf(31)
    partsOf(36)
    aSwipeEndsTheActivity()
    anActivityOutlivesTheSession()
    anEndCanLeaveTheLastState()
    aStaleDateIsPublishedWhenItPasses()
    aRefusalHasItsCode()
    aStartWaitsForThePermission()
    println("LiveUpdateTest passed")
}
