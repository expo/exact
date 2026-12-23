package exact.android

import android.graphics.Rect
import android.os.SystemClock
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import com.google.android.material.bottomnavigation.BottomNavigationView

/**
 * A queued DOWN belongs to the item displayed at downTime. A second tap on that
 * item must not reach a newly uncovered page action. Keep geometry in screen
 * coordinates so a moving window and a sheet use the same hit test.
 */
internal class TabInput(private val root: View, private val stop: () -> Unit) {
    private data class Frame(val start: Long, val cells: List<Rect>)
    private val frames = ArrayDeque<Frame>()
    private var bar: BottomNavigationView? = null
    private var replaced = false
    private val location = IntArray(2)
    private val radius = ViewConfiguration.get(root.context).scaledDoubleTapSlop
    private val recent = mutableListOf<Rect>()
    private var until = -1L
    private var invalid = -1L
    private var focusChanged = -1L
    private var touching = false

    init {
        root.viewTreeObserver.addOnPreDrawListener {
            measure()
            true
        }
        root.viewTreeObserver.addOnGlobalFocusChangeListener { _, _ ->
            focusChanged = SystemClock.uptimeMillis()
        }
    }

    fun attach(next: BottomNavigationView?) {
        bar = next
        replaced = true
        next?.addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ -> measure() }
    }

    private fun measure() {
        val view = bar
        if (view == null) {
            if (frames.lastOrNull()?.cells?.isNotEmpty() == true) record(emptyList())
            return
        }
        val last = frames.lastOrNull()?.cells
        if (!replaced && last != null && last.size == view.menu.size() && last.indices.all { i ->
                val child = view.findViewById<View>(view.menu.getItem(i).itemId)
                child.getLocationOnScreen(location)
                val cell = last[i]
                cell.left == location[0] && cell.top == location[1] &&
                    cell.width() == child.width && cell.height() == child.height
            }) return
        replaced = false
        val cells = List(view.menu.size()) { index ->
            val child = view.findViewById<View>(view.menu.getItem(index).itemId)
            child.getLocationOnScreen(location)
            Rect(location[0], location[1], location[0] + child.width, location[1] + child.height)
        }
        stop()
        record(cells)
    }

    private fun record(cells: List<Rect>) {
        frames.addLast(Frame(SystemClock.uptimeMillis(), cells))
        if (frames.size > 64) frames.removeFirst()
    }

    fun cancel() {
        invalid = SystemClock.uptimeMillis()
    }

    /** A key pressed before focus or its press changed cannot activate the tab focused now. */
    fun stale(event: KeyEvent): Boolean = event.activates && bar?.hasFocus() == true &&
        event.downTime <= maxOf(invalid, focusChanged)

    fun observeSheet(source: View, event: MotionEvent) {
        if (event.actionMasked == MotionEvent.ACTION_DOWN) {
            source.getLocationOnScreen(location)
            val x = location[0] + event.x.toInt()
            val y = location[1] + event.y.toInt()
            recent.clear()
            recent.add(Rect(x - radius, y - radius, x + radius, y + radius))
        }
        until = event.eventTime + ViewConfiguration.getDoubleTapTimeout()
    }

    fun consume(event: MotionEvent): Boolean {
        val first = event.actionMasked == MotionEvent.ACTION_DOWN
        if (!first && event.actionMasked != MotionEvent.ACTION_POINTER_DOWN) {
            if (touching) until = SystemClock.uptimeMillis() + ViewConfiguration.getDoubleTapTimeout()
            return false
        }
        root.getLocationOnScreen(location)
        val x = location[0] + event.getX(event.actionIndex).toInt()
        val y = location[1] + event.getY(event.actionIndex).toInt()
        if (first) {
            touching = false
            if (event.eventTime > until) recent.clear()
        }
        val current = bar != null && frames.lastOrNull()?.cells?.any { it.contains(x, y) } == true
        val repeated = !current && recent.any { it.contains(x, y) }
        val at = if (first) event.downTime else event.eventTime
        for (frame in frames.asReversed()) {
            if (frame.start > at) continue
            frame.cells.firstOrNull { it.contains(x, y) }?.let {
                touching = true
                if (it !in recent) recent.add(it)
            }
            if (frame.start < at) break
        }
        if (touching) until = SystemClock.uptimeMillis() + ViewConfiguration.getDoubleTapTimeout()
        // A second finger can join a page gesture, but ends a press on the bar.
        return repeated || if (current) !first || at <= invalid else touching
    }
}
