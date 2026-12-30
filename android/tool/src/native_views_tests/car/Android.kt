// The parts of Android that a car service meets.
package android.app

import android.content.Intent
import android.content.pm.ApplicationInfo
import android.content.pm.PackageManager

abstract class Service {
    val applicationInfo = ApplicationInfo()
    val packageManager = PackageManager
    val stopped = mutableListOf<Int>()

    open fun onCreate() {}
    open fun onUnbind(intent: Intent) = false
    open fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int = 1
    fun stopSelf(startId: Int) { stopped += startId }

    companion object {
        const val START_NOT_STICKY = 2
    }
}
