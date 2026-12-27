package android.view

class KeyEvent

class MotionEvent

class SurfaceView {
    var z = 0f
    var x = 0f
    var y = 0f
    var layoutParams = android.widget.FrameLayout.LayoutParams(-1, -1)

    fun requestApplyInsets() {}
}

class ViewTreeObserver {
    fun interface OnPreDrawListener {
        fun onPreDraw(): Boolean
    }

    var listener: OnPreDrawListener? = null
    fun addOnPreDrawListener(value: OnPreDrawListener) { listener = value }
    fun removeOnPreDrawListener(value: OnPreDrawListener) {
        check(listener === value)
        listener = null
    }
}
