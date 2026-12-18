package exact.android

import android.content.Intent
import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder

class ExactActivity {
    val packageName = "org.exact.settings"
    val isDestroyed = false
    val isFinishing = false
    val launched = mutableListOf<Pair<String, String>>()
    fun postOwnerResult(action: Runnable) = action.run()
    fun startActivity(intent: Intent) {
        launched.add(intent.action to intent.data.text)
    }
}

object Native {
    @JvmStatic external fun create(plan: ByteArray, width: Float, height: Float, font: Float,
        top: Float, right: Float, bottom: Float, left: Float, measurer: Any): Long
    @JvmStatic external fun takeDelta(h: Long): ByteArray?
    @JvmStatic external fun inFlightSeq(h: Long): Long
    @JvmStatic external fun acknowledgeDelta(h: Long, seq: Long, rev: Long, gen: Int): Boolean
    @JvmStatic external fun refuseDelta(h: Long, seq: Long, rev: Long, gen: Int): Boolean
    @JvmStatic external fun press(h: Long, rev: Long, node: Int, gen: Int, now: Long): Boolean
    @JvmStatic external fun destroy(h: Long)
    fun appAuthEpoch(app: Long): Long = app
}

object OpenUrlTest {
    @Suppress("UNUSED_PARAMETER")
    fun measure(text: String, size: Float, weight: Int, family: Int, italic: Boolean,
        line: Float, tabular: Boolean, max: Float, maxLines: Int, out: FloatArray) {
        floatArrayOf(50f, 20f, 16f).copyInto(out)
    }

    // Inline-text products use this entry point even for the plain button label.
    fun measureRuns(text: String, size: Float, weight: Int, family: Int, italic: Boolean,
        line: Float, tabular: Boolean, max: Float, maxLines: Int, out: FloatArray, runs: ByteArray?) {
        check(runs == null)
        measure(text, size, weight, family, italic, line, tabular, max, maxLines, out)
    }

    @JvmStatic fun main(args: Array<String>) {
        for (scheme in listOf("http", "https", "mailto", "tel", "editor", "own+app")) {
            check(openUrlScheme(scheme.uppercase() + "://example.com") == scheme)
        }
        check(openUrlScheme("app-settings:") == "app-settings")
        for (scheme in prohibited + "unknown") {
            check(openUrlScheme(scheme.uppercase() + ":payload") == null) { scheme }
        }
        for (invalid in listOf("/relative", "APP-SETTINGS:", "app-settings://other", "1bad:x", "https://%zz")) {
            check(openUrlScheme(invalid) == null) { invalid }
        }
        System.load(args[0])
        for (mode in listOf("command", "ack", "refuse", "signed-out")) {
            val plan = File(args[1], if (mode == "command") "command.plan" else "update.plan")
            val h = Native.create(plan.readBytes(), 390f, 844f, 16f, 0f, 0f, 0f, 0f, this)
            try {
                check(h != 0L)
                val activity = ExactActivity()
                fun drain() = activity.drainOpenUrls(h, if (mode == "signed-out") 1 else 0) { true }
                fun delta() = ByteBuffer.wrap(checkNotNull(Native.takeDelta(h))).order(ByteOrder.LITTLE_ENDIAN)
                val first = delta()
                val rev = first.long
                val gen = first.int
                check(Native.acknowledgeDelta(h, Native.inFlightSeq(h), rev, gen))
                check(Native.press(h, rev, args[2].toInt(), args[3].toInt(), 10))
                if (mode == "command") {
                    check(Native.takeDelta(h) == null)
                } else {
                    val frame = delta()
                    val seq = Native.inFlightSeq(h)
                    val revision = frame.long
                    val generation = frame.int
                    check(!Native.acknowledgeDelta(h, seq + 1, revision, generation))
                    drain()
                    check(activity.launched.isEmpty())
                    if (mode != "refuse") {
                        check(Native.acknowledgeDelta(h, seq, revision, generation))
                    } else {
                        check(Native.refuseDelta(h, seq, revision, generation))
                    }
                }
                drain()
                drain()
                val expected = listOf(
                    "android.settings.APPLICATION_DETAILS_SETTINGS" to "package:org.exact.settings",
                    "android.intent.action.VIEW" to "https://example.com",
                    "android.intent.action.VIEW" to "editor://item/🚀",
                )
                check(activity.launched == if (mode == "refuse" || mode == "signed-out") emptyList() else expected) {
                    "$mode delivered ${activity.launched}"
                }
            } finally {
                Native.destroy(h)
            }
        }
    }
}
