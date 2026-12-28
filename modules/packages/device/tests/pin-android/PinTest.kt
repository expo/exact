package exact.android

import android.app.Activity
import android.os.Build
import exact.android.app.Answer
import exact.android.app.Arguments
import exact.android.app.GeneratedLocalCalls
import kotlin.coroutines.*

internal typealias CommandTargets = Map<Pair<String, String>, Pair<Any, (String, Map<String, Any?>) -> Any?>>

internal interface OwnerGate {
    fun post(block: Runnable): Boolean
}

private const val ID = "local/@exact/device"
private const val PIN = "requestPinWidget"

private class Offer(val android: Activity = Activity(), private val choices: List<Pair<String, String>>? = null) {
    val context = ExactModuleContext(androidContext = android)
    private var reply: Result<ByteArray>? = null
    val home get() = android.home
    val waits get() = reply == null
    val listens get() = android.application.callbacks.isNotEmpty()

    /** The answer, or the code of the failure. */
    val answer get() = checkNotNull(reply) { "no answer" }.fold(
        { Arguments(it).run { boolean().also { end() } } },
        { (it as? ExactCallFailure)?.code ?: it.message },
    )

    fun ask() = apply {
        val arguments = Answer().run {
            list(listOf(Unit), 1) {
                record(2) {
                    option(choices) { all ->
                        list(all, 16) { (name, value) -> record(2) { text(name); text(value) } }
                    }
                    text("forecast")
                }
            }
            finish()
        }
        val invoke = suspend { GeneratedLocalCalls().invoke(context, ID, PIN, arguments) { _, _, _, _ -> error("view") } }
        invoke.startCoroutine(Continuation(EmptyCoroutineContext) {
            check(reply == null) { "a second answer" }
            reply = it
        })
    }
}

fun main() {
    // The host runs it only for a press, one at a time.
    check(GeneratedLocalCalls().presentation(ID, PIN) == emptySet<String>())

    // The person adds the widget, and its receiver gets the choice.
    val oslo = Offer(choices = listOf("city" to "oslo", "unit" to "c")).ask()
    val (widget, added) = checkNotNull(oslo.home.offered)
    check(widget.name == "exact.android.ExactWidget_666f726563617374")
    val store = checkNotNull(added).intent
    check(store.component == widget && store.action == "exact.android.WIDGET_ADDED")
    check(store.extras == mapOf("choices" to "city\u0000oslo\u0000unit\u0000c"))
    // The app is still in front until the launcher shows its offer.
    oslo.android.resume()
    check(oslo.waits)
    oslo.android.pause()
    oslo.home.widgets = intArrayOf(4, 7)
    check(oslo.waits)
    oslo.android.resume()
    check(oslo.answer == true && !oslo.listens)

    // The person closes the offer. A widget that goes meanwhile is no new one.
    val closed = Offer().ask()
    check(checkNotNull(closed.home.offered).second == null)
    closed.android.pause()
    closed.home.widgets = intArrayOf()
    closed.android.resume()
    check(closed.answer == "Cancelled" && !closed.listens)

    // A launcher that cannot add a widget, one that refuses this one, and Android 11.
    for (cannot in listOf<(Activity) -> Unit>(
        { it.home.isRequestPinAppWidgetSupported = false }, { it.home.takes = false }, { Build.VERSION.SDK_INT = 30 },
    )) {
        val refused = Offer(Activity().also(cannot)).ask()
        check(refused.answer == false && refused.home.offered == null && !refused.listens)
    }
    Build.VERSION.SDK_INT = 31

    // The call ends with its session, and answers no more.
    val gone = Offer().ask()
    gone.context.retire()
    check(!gone.listens && gone.waits)
}
