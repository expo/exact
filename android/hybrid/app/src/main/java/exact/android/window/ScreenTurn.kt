package exact.android

import android.app.Activity
import android.app.Application
import android.hardware.display.DisplayManager
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper

internal const val SCREEN_TURN = true

internal object ScreenTurnNative {
    /** The next resize of the session carries [turn]. */
    @JvmStatic external fun set(handle: Long, turn: Int)
}

// Added to `Display.getRotation` for a display that is naturally landscape.
private const val WIDE = 4

// Android gives a turned window its new size well within this time.
private const val SETTLE_MS = 1000L

/** How the screen was turned when a window had this size. */
internal open class TurnSample {
    var turn = 0

    /** The window kept its size through a quarter turn. */
    var settled = false
}

/** Android turns the display before the window has its new size, so a quarter turn waits for that size. */
internal fun WindowSample.readTurn(activity: Activity, last: WindowSample?) {
    val now = activity.screenTurn()
    val waits = last != null && !last.settled && width == last.width && height == last.height &&
        isLandscape(now) != isLandscape(last.turn)
    turn = if (waits) last.turn else now
}

internal fun WindowSample.turnedFrom(last: WindowSample) = turn != last.turn

internal fun WindowSample.sendTurn(handle: Long) = ScreenTurnNative.set(handle, turn)

/** Follow the display while the activity is started. */
internal fun ExactWindowInsets.watchTurn(activity: Activity) =
    activity.registerActivityLifecycleCallbacks(TurnWatch(this, activity.getSystemService(DisplayManager::class.java)))

@Suppress("DEPRECATION")
private fun Activity.screenTurn(): Int {
    val screen = (if (Build.VERSION.SDK_INT >= 30) display else windowManager.defaultDisplay) ?: return 0
    val wide = screen.mode.physicalWidth > screen.mode.physicalHeight
    return screen.rotation + if (wide) WIDE else 0
}

private fun isLandscape(turn: Int) = (turn % 2 == 1) != (turn >= WIDE)

// A half turn changes the display and sends no configuration change.
private class TurnWatch(private val window: ExactWindowInsets, private val displays: DisplayManager) :
    Application.ActivityLifecycleCallbacks, DisplayManager.DisplayListener, Runnable {
    private val handler = Handler(Looper.getMainLooper())

    override fun onActivityStarted(activity: Activity) {
        displays.registerDisplayListener(this, handler)
        look()
    }

    override fun onActivityStopped(activity: Activity) {
        displays.unregisterDisplayListener(this)
        handler.removeCallbacks(this)
    }

    override fun onDisplayChanged(id: Int) = look()

    private fun look() {
        window.resample()
        handler.removeCallbacks(this)
        handler.postDelayed(this, SETTLE_MS)
    }

    /** A floating window can keep its size, and then has no new one to wait for. */
    override fun run() {
        val last = window.current
        last.settled = true
        window.resample()
        last.settled = false
    }

    override fun onDisplayAdded(id: Int) {}
    override fun onDisplayRemoved(id: Int) {}
    override fun onActivityCreated(activity: Activity, state: Bundle?) {}
    override fun onActivityResumed(activity: Activity) {}
    override fun onActivityPaused(activity: Activity) {}
    override fun onActivitySaveInstanceState(activity: Activity, state: Bundle) {}
    override fun onActivityDestroyed(activity: Activity) {}
}
