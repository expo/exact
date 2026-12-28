package exact.modules.exact_sensors

import android.app.Activity
import android.app.Application
import android.hardware.Sensor
import android.hardware.SensorEvent
import android.hardware.SensorEventListener
import android.hardware.SensorManager
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import exact.android.ExactModuleContext
import kotlin.coroutines.Continuation
import kotlin.coroutines.resume
import kotlin.coroutines.suspendCoroutine

internal suspend fun hingeChanges(
    context: ExactModuleContext,
    emit: suspend (HingeState) -> Unit,
): HingeState {
    suspendCoroutine { ready -> Handler(Looper.getMainLooper()).post { ready.resume(Unit) } }
    val activity = checkNotNull(context.androidContext as? Activity)
    val manager = activity.getSystemService(SensorManager::class.java)
    val sensor = if (Build.VERSION.SDK_INT >= 30) manager?.getDefaultSensor(Sensor.TYPE_HINGE_ANGLE) else null
    val none = HingeState(null, "none")
    if (manager == null || sensor == null) return none.also { emit(it) }

    var waiting: Continuation<Unit>? = null
    var latest: HingeState? = null
    var open = true
    fun offer(value: HingeState) {
        latest = value
        val wake = waiting
        waiting = null
        wake?.resume(Unit)
    }
    val listener = object : SensorEventListener, Application.ActivityLifecycleCallbacks {
        var active = false

        override fun onSensorChanged(event: SensorEvent) {
            if (!active) return
            val angle = event.values[0].toDouble()
            val status = when {
                angle <= 0 -> "closed"
                angle >= 180 -> "fullyOpen"
                else -> "partiallyOpen"
            }
            offer(HingeState(angle, status))
        }

        override fun onActivityStarted(activity: Activity) {
            if (active || !open) return
            active = manager.registerListener(this, sensor, SensorManager.SENSOR_DELAY_GAME)
            if (!active) offer(none)
        }

        override fun onActivityStopped(activity: Activity) {
            if (active) manager.unregisterListener(this)
            active = false
            offer(none)
        }

        override fun onAccuracyChanged(sensor: Sensor, accuracy: Int) {}
        override fun onActivityCreated(activity: Activity, state: Bundle?) {}
        override fun onActivityResumed(activity: Activity) {}
        override fun onActivityPaused(activity: Activity) {}
        override fun onActivitySaveInstanceState(activity: Activity, state: Bundle) {}
        override fun onActivityDestroyed(activity: Activity) {}
    }
    activity.registerActivityLifecycleCallbacks(listener)
    try {
        context.onStop {
            open = false
            offer(none)
        }
        listener.onActivityStarted(activity)
        var sent: HingeState? = null
        while (open) {
            val next = latest
            if (sent == next) {
                suspendCoroutine { waiting = it }
            } else {
                sent = next
                emit(checkNotNull(next))
            }
        }
    } finally {
        activity.unregisterActivityLifecycleCallbacks(listener)
        manager.unregisterListener(listener)
    }
    return none
}
