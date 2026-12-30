package android.content

class Intent() {
    constructor(context: Context, type: Class<*>) : this()
    constructor(action: String) : this() { this.action = action }
    var targetPackage: String? = null
        private set
    fun setPackage(pkg: String) = apply { targetPackage = pkg }
    var action: String? = null
        private set
    private val extras = mutableMapOf<String, Any>()
    fun setAction(value: String) = apply { action = value }
    fun putExtra(key: String, value: Any) = apply { extras[key] = value }
    @Suppress("UNCHECKED_CAST")
    fun <T> getParcelableExtra(key: String): T? = extras[key] as T?
}

abstract class BroadcastReceiver {
    abstract fun onReceive(context: Context, intent: Intent)
}

class IntentFilter {
    val actions = mutableSetOf<String>()
    fun addAction(action: String) { actions += action }
}
