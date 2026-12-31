package android.app

import android.content.ComponentName
import android.content.Intent
import android.content.pm.PackageManager

open class Activity {
    var intent = Intent("android.intent.action.SEND")
    val componentName = ComponentName(javaClass.name)
    val packageManager = PackageManager()
    val started = mutableListOf<Intent>()
    var finished = 0

    protected open fun onCreate(savedInstanceState: android.os.Bundle?) {}
    fun startActivities(intents: Array<Intent>) {
        started += intents
    }
    fun finishAndRemoveTask() {
        finished++
    }
}
