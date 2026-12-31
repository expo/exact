@file:Suppress("UNUSED_PARAMETER")

package dev.exact.shell

import android.app.Activity
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.SurfaceView
import android.widget.FrameLayout

/** The JVM has no SurfaceView or sensor service. Only the hardware answer is used. */
class ExactWorldSurface(private val sensor: Boolean) {
    constructor(activity: Activity, game: String, canvas: String, listener: Listener) : this(false)
    fun accelerometerAvailable(): Boolean? = sensor

    interface Listener {
        fun onReady()
        fun onFailure(message: String)
        fun onRecord(json: String)
        fun onTouch(event: MotionEvent)
    }
    companion object {
        const val POST_ACCEPTED = 0
        const val POST_FULL = 1
        const val POST_OVERSIZED = 2
        const val POST_CLOSED = 3
    }
    fun attachTo(layout: FrameLayout): SurfaceView = error("unmounted")
    fun postMessage(text: String): Int = error("unexpected post")
    fun onStart() {}
    fun onStop() {}
    fun onPause() {}
    fun onResume() {}
    fun onDestroy() {}
    fun onWindowFocusChanged(focused: Boolean) {}
    fun onTrimMemory(level: Int) {}
    fun dispatchKeyEvent(event: KeyEvent) = false
    fun dispatchGenericMotionEvent(event: MotionEvent) = false
}
