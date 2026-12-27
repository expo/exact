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

class AppWidgetManager(private val options: Bundle) {
    lateinit var shown: RemoteViews
    fun getAppWidgetIds(provider: ComponentName) = intArrayOf(1)
    fun getAppWidgetOptions(id: Int) = options
    fun updateAppWidget(id: Int, views: RemoteViews) { shown = views }

    companion object {
        const val OPTION_APPWIDGET_SIZES = "appWidgetSizes"
        const val OPTION_APPWIDGET_MIN_WIDTH = "appWidgetMinWidth"
        const val OPTION_APPWIDGET_MAX_HEIGHT = "appWidgetMaxHeight"
        @JvmStatic fun getInstance(context: Context) = AppWidgetManager(Bundle(null))
    }
}
