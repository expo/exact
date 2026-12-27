package android.view.accessibility

class AccessibilityManager {
    fun interface AccessibilityStateChangeListener {
        fun onAccessibilityStateChanged(enabled: Boolean)
    }
    var listener: AccessibilityStateChangeListener? = null
    var isEnabled = false
        set(value) {
            field = value
            listener?.onAccessibilityStateChanged(value)
        }
    fun addAccessibilityStateChangeListener(next: AccessibilityStateChangeListener) {
        check(listener == null)
        listener = next
    }
    fun removeAccessibilityStateChangeListener(last: AccessibilityStateChangeListener) {
        check(listener === last)
        listener = null
    }
}

class AccessibilityEvent {
    var contentChangeTypes = 0
    companion object {
        const val TYPE_WINDOW_CONTENT_CHANGED = 2048
        const val CONTENT_CHANGE_TYPE_TEXT = 2
    }
}

class AccessibilityNodeInfo {
    var text: CharSequence? = null
    var contentDescription: CharSequence? = null
    var liveRegion = 0
}
