package exact.android

import android.graphics.Rect
import android.view.View
import android.view.ViewGroup
import android.view.accessibility.AccessibilityNodeInfo
import android.view.inspector.WindowInspector
import java.io.PrintWriter

/** Only tasks posted by the accessibility call can refuse its press. A timer or HTTP reply
 * can run on the same owner between those tasks. */
internal class PressOwner(threadName: String) : OwnerGate(threadName) {
    private class Press { var refusal: String? = null }
    private val ui = Thread.currentThread()
    private var sending: Press? = null // UI thread
    private var running: Press? = null // owner thread

    override fun post(block: Runnable): Boolean {
        if (Thread.currentThread() !== ui) return super.post(block)
        val press = sending ?: return super.post(block)
        return super.post {
            running = press
            try {
                block.run()
            } finally {
                running = null
            }
        }
    }

    fun noteRefusal(error: String) {
        running?.let { if (it.refusal == null) it.refusal = error }
    }

    /** [drain] takes the error that an earlier turn left, before the press runs. */
    fun perform(drain: () -> Unit = {}, action: () -> List<String>): List<String> {
        execute { drain() }
        val press = Press()
        sending = press
        val answer = try {
            action()
        } finally {
            sending = null
        }
        if (answer.first() != "done") return answer
        return submitSync { press.refusal?.let { listOf("refused", it) } ?: answer } ?: listOf("failed")
    }
}

/** Answers `dumpsys activity <package>`, and `press <testId> [<action>]` after it for `exact press android`. */
internal fun ExactActivity.dumpScreen(writer: PrintWriter, args: Array<String>?) {
    if (args?.getOrNull(0) != "press" || args.size < 2) {
        return dumpScreen(writer, WindowInspector.getGlobalWindowViews())
    }
    val page = window.decorView
    val windows = dialogHost.exposedWindows(page)
    val answer = if (activityResumed && windows.any { it.hasWindowFocus() }) {
        owner.perform({ drainOwner() }) { pressElement(args[1], args.getOrNull(2), windows, page) }
    } else listOf("background")
    writer.println("  press " + answer[0])
    for (i in 1 until answer.size) writer.println("  press-detail " + answer[i].oneLine())
}

/** Writes what every window of the app shows, one element a line, also while the page keeps changing. */
internal fun dumpScreen(writer: PrintWriter, windows: List<View>) {
    for (window in windows) for (element in window.elements()) writer.dumpElement(element.info)
}

private class Element(private val view: View, private val virtual: Int?, val info: AccessibilityNodeInfo) {
    val testId = info.viewIdResourceName?.substringAfter(":id/").orEmpty()
    val node = virtual?.let { (view as ExactCanvasView).scene.nodes[it] }

    fun perform(action: Int): Boolean =
        if (virtual == null) view.performAccessibilityAction(action, null)
        else (view as ExactCanvasView).ax.performAction(virtual, action, null)

    fun isDisabledAction(matches: (CharSequence) -> Boolean) =
        ELEMENT_ACTIONS && node != null && view is ExactCanvasView && view.scene.isActionDisabled(node, view, matches)
}

private fun View.elements(): Sequence<Element> = sequence {
    if (!isShown) return@sequence
    val view = this@elements
    if (view is ExactCanvasView) {
        for (id in view.ax.exposedVirtualIds()) {
            view.ax.createAccessibilityNodeInfo(id)?.let { yield(Element(view, id, it)) }
        }
    } else {
        view.createAccessibilityNodeInfo()?.let { yield(Element(view, null, it)) }
    }
    if (view is ViewGroup) for (i in 0 until view.childCount) yieldAll(view.getChildAt(i).elements())
}

/**
 * Runs the action [name] of the element with [testId], or its click, through its accessibility node, as a
 * screen reader does. The answer is a word, and after `unoffered` the names that the element offers.
 */
internal fun pressElement(testId: String, name: String?, windows: List<View>, page: View): List<String> {
    val element = windows.asSequence().flatMap { it.elements() }.find { it.testId == testId && it.info.isVisibleToUser }
        ?: return listOf(if (page.mounts(testId)) "hidden" else "missing")
    if (name == null) {
        if (!element.info.isEnabled) return listOf("disabled")
        if (!element.info.isClickable) return listOf("unpressable")
        return listOf(if (element.perform(AccessibilityNodeInfo.ACTION_CLICK)) "done" else "failed")
    }
    val offered = element.info.actionList.filter { !it.label.isNullOrEmpty() }
    val requested = name.oneLine()
    fun matches(label: CharSequence) = label.oneLine() == requested
    val named = offered.filter { matches(it.label) }
    return when {
        named.size > 1 -> listOf("ambiguous")
        named.size == 1 -> listOf(if (element.perform(named[0].id)) "done" else "failed")
        element.isDisabledAction(::matches) -> listOf("disabled")
        else -> listOf("unoffered") + offered.map { it.label.toString() }
    }
}

/** Whether a canvas in the view has an element with [testId], also one that a screen reader cannot reach. */
private fun View.mounts(testId: String): Boolean =
    this is ExactCanvasView && scene.nodes.values.any { it.testId == testId } ||
        this is ViewGroup && (0 until childCount).any { getChildAt(it).mounts(testId) }

private fun CharSequence.oneLine() = toString().replace('\n', ' ')

private fun PrintWriter.dumpElement(info: AccessibilityNodeInfo) {
    val testId = info.viewIdResourceName?.substringAfter(":id/").orEmpty()
    val text = if (info.isPassword) "" else (info.text ?: info.contentDescription ?: "").oneLine()
    if (!info.isVisibleToUser || testId.isEmpty() && text.isEmpty()) return
    val box = Rect().also(info::getBoundsInScreen)
    println("  element [${box.left},${box.top}][${box.right},${box.bottom}] testId=\"$testId\" text=\"$text\"")
}
