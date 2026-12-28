package exact.android

import android.os.Handler
import android.os.Looper
import android.view.View
import android.view.ViewGroup
import android.view.inspector.WindowInspector
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/** Only the Firebase service thread waits. A busy or closing window keeps the alert. */
object QuietPush {
    @JvmStatic private external fun matches(handle: Long, revision: Long, path: String): Boolean

    fun shown(path: String): Boolean {
        val main = Looper.getMainLooper()
        if (Looper.myLooper() == main || path.length > 2048) return false
        val ui = Handler(main)
        val done = CountDownLatch(1)
        var quiet = false
        ui.post {
            val canvas = focusedCanvas()
            val activity = canvas?.context as? ExactActivity
            if (activity == null || !activity.activityResumed || canvas.isDirty) {
                done.countDown()
                return@post
            }
            val revision = activity.scene.revision
            val accepted = activity.owner.post {
                val handle = activity.sessionHandle
                if (matches(handle, revision, path)) {
                    ui.post {
                        quiet = activity.sessionHandle == handle && activity.activityResumed &&
                            activity.scene.revision == revision && !canvas.isDirty && focusedCanvas() === canvas
                        done.countDown()
                    }
                } else done.countDown()
            }
            if (!accepted) done.countDown()
        }
        return try {
            done.await(1, TimeUnit.SECONDS) && quiet
        } catch (_: InterruptedException) {
            Thread.currentThread().interrupt()
            false
        }
    }

    private fun focusedCanvas(): ExactCanvasView? {
        val root = WindowInspector.getGlobalWindowViews().singleOrNull { it.hasWindowFocus() } ?: return null
        return canvasIn(root)
    }

    private fun canvasIn(view: View): ExactCanvasView? {
        if (!view.isShown || view.alpha == 0f) return null
        if (view is ExactCanvasView) {
            val activity = view.context as? ExactActivity ?: return null
            return view.takeIf { activity.javaClass == ExactActivity::class.java && it.isLaidOut }
        }
        if (view is ViewGroup) {
            for (i in 0 until view.childCount) canvasIn(view.getChildAt(i))?.let { return it }
        }
        return null
    }
}
