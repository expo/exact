package android.appwidget

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.widget.RemoteViews

abstract class AppWidgetProvider {
    class Result { fun finish() = Unit }
    fun goAsync() = Result()
    open fun onReceive(context: Context, intent: Intent) = Unit
}

class AppWidgetManager(private val options: Bundle, private val ids: IntArray = intArrayOf()) {
    lateinit var shown: RemoteViews
    fun getAppWidgetIds(provider: ComponentName) = ids
    fun getAppWidgetOptions(id: Int) = options
    fun updateAppWidget(id: Int, views: RemoteViews) { shown = views }

    companion object {
        const val OPTION_APPWIDGET_SIZES = "appWidgetSizes"
        const val OPTION_APPWIDGET_MIN_WIDTH = "appWidgetMinWidth"
        const val OPTION_APPWIDGET_MAX_HEIGHT = "appWidgetMaxHeight"
        const val ACTION_APPWIDGET_DELETED = "android.appwidget.action.APPWIDGET_DELETED"
        const val ACTION_APPWIDGET_RESTORED = "android.appwidget.action.APPWIDGET_RESTORED"
        const val EXTRA_APPWIDGET_ID = "appWidgetId"
        const val EXTRA_APPWIDGET_IDS = "appWidgetIds"
        const val EXTRA_APPWIDGET_OLD_IDS = "appWidgetOldIds"
        @JvmStatic fun getInstance(context: Context) = context.home
    }
}
