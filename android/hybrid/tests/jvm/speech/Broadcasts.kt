package android.content

abstract class BroadcastReceiver {
    abstract fun onReceive(context: Context, intent: Intent)
}

class Intent

class IntentFilter {
    fun addAction(name: String) = Unit
}
