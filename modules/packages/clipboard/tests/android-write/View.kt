package android.view

class Window {
    val decorView = View()
}

class View {
    val viewTreeObserver = ViewTreeObserver()
}

class ViewTreeObserver {
    fun interface OnWindowFocusChangeListener {
        fun onWindowFocusChanged(focus: Boolean)
    }

    var observer: OnWindowFocusChangeListener? = null
    fun addOnWindowFocusChangeListener(value: OnWindowFocusChangeListener) {
        observer = value
    }

    fun removeOnWindowFocusChangeListener(value: OnWindowFocusChangeListener) {
        check(observer === value)
        observer = null
    }
}
