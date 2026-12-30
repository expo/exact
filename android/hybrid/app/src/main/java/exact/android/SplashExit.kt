package exact.android

import android.annotation.TargetApi
import android.view.View
import android.view.ViewGroup
import android.view.Window
import android.window.SplashScreenView

/** One activity's splash, driven only by the UI thread. */
internal class SplashExit(
    private val post: (Runnable, Long) -> Boolean,
    private val cancel: (Runnable) -> Unit,
    clearBackground: () -> Unit,
) {
    private var ready = false
    private var removeView: (() -> Unit)? = null
    private val dismiss = Runnable { finish() }
    var backgroundCleared = false
        private set

    // Both windows can commit. A timeout releases only the splash.
    private var firstFrame: Runnable? = Runnable {
        if (!backgroundCleared) {
            backgroundCleared = true
            clearBackground()
            finish()
        }
    }

    /** Whether the window's next frame has the page. */
    val hasPage get() = firstFrame == null

    fun afterApply(scene: SceneState): Runnable? {
        val frame = firstFrame ?: return null
        if (scene.nodes.isEmpty()) return null
        if (scene.nodes.size == 1) {
            val root = scene.roots.singleOrNull()?.let(scene.nodes::get)
            if (root != null && root.kind == KIND_BOX && !root.isDialogRoot && root.children.isEmpty()) return null
        }
        firstFrame = null
        return frame
    }

    fun handoff(separateWindow: Boolean = false, remove: () -> Unit) {
        if (ready || separateWindow) {
            remove()
            return
        }
        removeView = remove
        if (!post(dismiss, 1_000L)) finish()
    }

    fun finish() {
        ready = true
        val remove = removeView ?: return
        removeView = null
        cancel(dismiss)
        remove()
    }
}

/**
 * Hides the splash that Android adds to a window that `hasPage` already. Android can take its own splash window away a
 * frame before this one is drawn, and the page would show, then be covered again.
 */
@TargetApi(31)
internal fun hideLateSplash(window: Window, hasPage: () -> Boolean) {
    (window.decorView as ViewGroup).setOnHierarchyChangeListener(object : ViewGroup.OnHierarchyChangeListener {
        override fun onChildViewAdded(parent: View, child: View) {
            if (child is SplashScreenView && hasPage()) child.visibility = View.INVISIBLE
        }

        override fun onChildViewRemoved(parent: View, child: View) = Unit
    })
}
