package android.content

class ContentResolver

open class Context {
    val applicationContext get() = this
    val contentResolver = ContentResolver()
    val services = mutableMapOf<Class<*>, Any>()
    val receivers = mutableListOf<BroadcastReceiver>()

    fun <T> getSystemService(type: Class<T>): T = type.cast(services[type])
    fun registerReceiver(receiver: BroadcastReceiver, filter: IntentFilter): Intent? {
        receivers.add(receiver)
        return null
    }
    fun registerReceiver(receiver: BroadcastReceiver, filter: IntentFilter, flags: Int) =
        registerReceiver(receiver, filter)
    fun unregisterReceiver(receiver: BroadcastReceiver) = check(receivers.remove(receiver))

    companion object { const val RECEIVER_NOT_EXPORTED = 4 }
}
