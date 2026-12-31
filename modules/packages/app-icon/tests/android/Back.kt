package android.window

fun interface OnBackInvokedCallback {
    fun onBackInvoked()
}

class OnBackInvokedDispatcher {
    companion object { const val PRIORITY_DEFAULT = 0 }
    var active: OnBackInvokedCallback? = null

    fun registerOnBackInvokedCallback(priority: Int, callback: OnBackInvokedCallback) {
        check(priority == PRIORITY_DEFAULT && active == null)
        active = callback
    }

    fun unregisterOnBackInvokedCallback(callback: OnBackInvokedCallback) {
        check(active === callback)
        active = null
    }
}

object SystemOnBackInvokedCallbacks {
    class MoveTaskToBack(private val activity: android.app.Activity) : OnBackInvokedCallback {
        override fun onBackInvoked() {
            activity.moveTaskToBack(true)
        }
    }

    fun moveTaskToBackCallback(activity: android.app.Activity): OnBackInvokedCallback {
        check(android.os.Build.VERSION.SDK_INT >= 36)
        return MoveTaskToBack(activity)
    }
}
