package android.widget

import android.view.SurfaceView

class FrameLayout {
    class LayoutParams(var width: Int, var height: Int)
    val viewTreeObserver = android.view.ViewTreeObserver()
    val children = ArrayList<SurfaceView>()
    val later = ArrayList<Runnable>()

    fun removeView(view: SurfaceView) {
        check(children.remove(view))
    }

    fun removeCallbacks(run: Runnable) = later.removeAll { it === run }

    fun postDelayed(run: Runnable, afterMs: Long): Boolean {
        check(afterMs > 0)
        return later.add(run)
    }
}
