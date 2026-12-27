package android.content

import android.app.NotificationManager
import android.net.Uri

class PackageManager {
    fun getLaunchIntentForPackage(name: String): Intent? = Intent("main:$name")
}

class ApplicationInfo {
    fun loadLabel(packages: PackageManager): CharSequence = "Ring"
}

/** The receivers of an app. Its contexts share them. */
class Broadcasts {
    class Registered(val receiver: BroadcastReceiver, val filter: IntentFilter, val permission: String?, val flags: Int)

    val registered = mutableListOf<Registered>()
}

abstract class BroadcastReceiver {
    abstract fun onReceive(context: Context, intent: Intent)
}

class IntentFilter(val action: String)

open class Context {
    companion object { const val RECEIVER_NOT_EXPORTED = 4 }

    var broadcasts = Broadcasts()
    fun registerReceiver(receiver: BroadcastReceiver, filter: IntentFilter, permission: String?, handler: Any?, flags: Int): Intent? {
        broadcasts.registered.add(Broadcasts.Registered(receiver, filter, permission, flags))
        return null
    }
    fun unregisterReceiver(receiver: BroadcastReceiver) = check(broadcasts.registered.removeAll { it.receiver === receiver })
    fun sendBroadcast(intent: Intent) {
        check(intent.target == packageName) { "another app can read ${intent.action}" }
        for (row in broadcasts.registered.toList()) if (row.filter.action == intent.action) row.receiver.onReceive(this, intent)
    }
    val packageName = "dev.exact.ring"
    val applicationContext: Context get() = this
    val packageManager = PackageManager()
    val applicationInfo = ApplicationInfo()
    val notifications = NotificationManager()
    @Suppress("UNCHECKED_CAST")
    fun <T> getSystemService(type: Class<T>): T = notifications.also { check(type.isInstance(it)) } as T
}

class Intent(var action: String) {
    companion object {
        const val ACTION_VIEW = "view"
        const val FLAG_ACTIVITY_SINGLE_TOP = 1
        const val FLAG_ACTIVITY_CLEAR_TOP = 2
    }

    var data: Uri? = null
    var flags = 0
    var identifier: String? = null
    var target: String? = null
    private val extras = mutableMapOf<String, Array<String>>()
    fun setPackage(name: String) = apply { target = name }
    fun putExtra(name: String, value: Array<String>) = apply { extras[name] = value }
    fun getStringArrayExtra(name: String): Array<String>? = extras[name]
    fun setAction(action: String) = apply { this.action = action }
    fun setData(data: Uri) = apply { this.data = data }
    fun addFlags(flags: Int) = apply { this.flags = this.flags or flags }
    fun setIdentifier(identifier: String) = apply { this.identifier = identifier }
}
