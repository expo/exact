package exact.android

import android.content.Intent
import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder

class ExactActivity : android.app.Activity() {
    var activityResumed = false
    val callbacks = mutableListOf<android.app.Application.ActivityLifecycleCallbacks>()
    fun registerActivityLifecycleCallbacks(callback: android.app.Application.ActivityLifecycleCallbacks) {
        callbacks.add(callback)
    }
    fun unregisterActivityLifecycleCallbacks(callback: android.app.Application.ActivityLifecycleCallbacks) {
        callbacks.remove(callback)
    }
    fun resume() {
        activityResumed = true
        callbacks.toList().forEach { it.onActivityPostResumed(this) }
        check(callbacks.isEmpty())
    }
    var sessionHandle = 0L
    val owner = this
    lateinit var queued: Runnable
    fun execute(task: Runnable) {
        check(activityResumed) { "Tap queued before presentation was available" }
        queued = task
    }
    fun nowMs() = 10L
    fun drainOwner() = Unit
}

private object LocalCalls {
    external fun take(handle: Long): ByteArray?
}

fun main(args: Array<String>) {
    val alias = "exact.android.ReminderTap"
    val fields = arrayOf("gate", "Visitor", "Door")
    check(takeReminder(Intent("exact.android.ExactActivity", fields), false) == null)
    check(takeReminder(Intent(alias, fields, Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY or 1), false) == null)
    check(takeReminder(Intent(alias, fields), true) == null)
    check(takeReminder(Intent(alias, arrayOf("gate")), false) == null)
    val intent = Intent(alias, fields)
    val tap = checkNotNull(takeReminder(intent, false))
    check(takeReminder(intent, false) == null)
    check(tap == """{"id":"gate","title":"Visitor","body":"Door","action":"","reply":"","data":"{}"}""")

    System.load(args[0])
    val app = Native.appCreate(File(args[1]).readBytes())
    val waker = object : AuthFenceWaker {
        override fun onAuthFenceWake() {}
    }
    val h = Native.createInApp(app, 1, true, false, "/", null, null, 390f, 844f, 16f,
        0f, 0f, 0f, 0f, true, Measurer, waker)
    try {
        check(h != 0L)
        val activity = ExactActivity()
        check(activity.queueReminder(Intent(alias, fields), false))
        activity.resume()
        activity.sessionHandle = h
        activity.queued.run()
        val bytes = checkNotNull(LocalCalls.take(h))
        val call = ByteBuffer.wrap(bytes).order(ByteOrder.LITTLE_ENDIAN)
        check(call.int == call.remaining())
        check(call.long > 0) // Ticket
        check(call.long > 0) { "The handler lost user activation" }
        check(bytes.decodeToString().contains("gate"))
        check(LocalCalls.take(h) == null)
    } finally {
        Native.destroy(h)
        Native.appDestroy(app)
    }
}
