package exact.modules.exact_device

import android.app.Activity
import android.app.Application
import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.content.ComponentName
import android.content.Intent
import android.os.Build
import android.os.Bundle
import exact.android.ExactCallFailure
import exact.android.ExactModuleContext
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import kotlin.coroutines.suspendCoroutine

/**
 * Asks the launcher to offer the widget of `kind`, and says whether it can. Runs on the main thread,
 * and the host lets one offer hold the screen. Android does not say that a person closed the offer:
 * the app is then in front again, and has no more widgets than before.
 */
internal suspend fun requestPinWidget(context: ExactModuleContext, kind: String, configuration: List<WidgetChoice>?): Boolean {
    val activity = checkNotNull(context.androidContext) as Activity
    val manager = activity.getSystemService(AppWidgetManager::class.java)
    // The app has its widgets from Android 12.
    if (Build.VERSION.SDK_INT < 31 || manager?.isRequestPinAppWidgetSupported != true) return false
    val name = kind.encodeToByteArray().joinToString("") { "%02x".format(it) }
    val widget = ComponentName(activity, "exact.android.ExactWidget_$name")
    val before = manager.getAppWidgetIds(widget).toSet()
    // The widget's own receiver stores the choices, also when the app is gone by then.
    val added = configuration?.let { choices ->
        val text = choices.flatMap { listOf(it.name, it.value) }.joinToString("\u0000")
        val store = Intent("exact.android.WIDGET_ADDED").setComponent(widget).putExtra("choices", text)
        // The launcher's answer adds the number of the widget.
        PendingIntent.getBroadcast(activity, 0, store, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_MUTABLE)
    }
    return suspendCoroutine { reply ->
        val returns = Returns(activity) {
            if (manager.getAppWidgetIds(widget).any { it !in before }) reply.resume(true)
            else reply.resumeWithException(ExactCallFailure("Cancelled", "No widget was added."))
        }
        activity.application.registerActivityLifecycleCallbacks(returns)
        context.onStop { returns.stop() }
        try {
            if (!manager.requestPinAppWidget(widget, null, added) && returns.stop()) reply.resume(false)
        } catch (error: RuntimeException) {
            if (returns.stop()) reply.resumeWithException(error)
        }
    }
}

/** Runs [then] once, when [activity] is in front again after something covered it. */
private class Returns(private val activity: Activity, private val then: () -> Unit) : Application.ActivityLifecycleCallbacks {
    private var covered = false
    private var open = true

    /** Whether nothing stopped it before. */
    fun stop(): Boolean = open.also {
        open = false
        activity.application.unregisterActivityLifecycleCallbacks(this)
    }

    override fun onActivityPaused(paused: Activity) {
        if (paused === activity) covered = true
    }

    override fun onActivityResumed(resumed: Activity) {
        if (resumed === activity && covered && stop()) then()
    }

    override fun onActivityCreated(activity: Activity, state: Bundle?) = Unit
    override fun onActivityStarted(activity: Activity) = Unit
    override fun onActivityStopped(activity: Activity) = Unit
    override fun onActivitySaveInstanceState(activity: Activity, state: Bundle) = Unit
    override fun onActivityDestroyed(activity: Activity) = Unit
}
