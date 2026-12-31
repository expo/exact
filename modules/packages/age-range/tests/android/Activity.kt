package android.app

import android.content.Context
import com.google.android.play.agesignals.testing.FakeAgeSignalsManager

class Activity(var manager: FakeAgeSignalsManager = FakeAgeSignalsManager()) : Context() {
    val applicationContext = this
    val isFinishing = false
    val isDestroyed = false
    fun requestPermissions(names: Array<String>, code: Int): Unit = error("Unexpected permission request")
    fun startActivityForResult(intent: android.content.Intent, code: Int): Unit = error("Unexpected activity")
    fun finishActivity(code: Int): Unit = error("Unexpected activity")
}
