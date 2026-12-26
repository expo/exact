package android.content

import android.content.pm.PackageManager
import android.net.ConnectivityManager
import android.net.nsd.NsdManager
import android.net.wifi.WifiManager
import java.util.concurrent.Executor

class Configuration

class Resources { val configuration = Configuration() }

open class Context {
    var allowed = true
    val resources = Resources()
    val mainExecutor = Executor { it.run() }
    val applicationContext get() = this
    val nsd = NsdManager()
    val connectivity = ConnectivityManager()
    val wifi = WifiManager()
    /** Each new context asks the system through a client of its own. */
    val others = mutableListOf<Context>()

    fun createConfigurationContext(configuration: Configuration) = Context().also { others.add(it) }
    fun checkSelfPermission(name: String): Int {
        check(name == "android.permission.ACCESS_LOCAL_NETWORK")
        return if (allowed) PackageManager.PERMISSION_GRANTED else PackageManager.PERMISSION_DENIED
    }
    @Suppress("UNCHECKED_CAST")
    fun <T> getSystemService(type: Class<T>): T = listOf(nsd, connectivity, wifi).single { type.isInstance(it) } as T
}
