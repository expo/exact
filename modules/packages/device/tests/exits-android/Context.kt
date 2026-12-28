package android.content

import android.app.ActivityManager
import android.content.pm.PackageManager

class Context {
    val packageName = "dev.exact.exits"
    val packageManager = PackageManager()
    val activity = ActivityManager()

    @Suppress("UNCHECKED_CAST")
    fun <T> getSystemService(type: Class<T>): T = activity.also { check(type == ActivityManager::class.java) } as T
}
