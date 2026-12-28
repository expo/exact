package exact.android

import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProviderInfo
import android.content.ComponentName
import android.content.Context
import android.os.Build
import android.util.SizeF

/** The widths and the heights of a launcher's cell, in dp. A preview has the largest box that fits. */
private val CELL_WIDTHS = listOf(64f, 78f, 92f)
private val CELL_HEIGHTS = listOf(76f, 92f, 108f)

/**
 * Shows each widget in the launcher's list as the app draws it, with the values of `preview`
 * (LLP 1126.000 D16). Android has this from version 15, and limits how often an app does it:
 * https://developer.android.com/develop/ui/views/appwidgets/enhance#generated-previews
 */
internal fun previewWidgets(context: Context) {
    if (Build.VERSION.SDK_INT < 35) return
    val app = context.applicationContext
    Thread({ drawPreviews(app) }, "ExactWidgetPreviews").apply { priority = Thread.MIN_PRIORITY }.start()
}

/** The app can come to the front again before this is ready, and the second run then finds the first one's drawings. */
@Synchronized
internal fun drawPreviews(
    context: Context,
    draw: (String, String, ComponentName, List<SizeF>) -> android.widget.RemoteViews? = { kind, slug, provider, sizes ->
        WidgetViews(context, kind, slug, provider).preview(sizes)
    },
) {
    val home = AppWidgetProviderInfo.WIDGET_CATEGORY_HOME_SCREEN
    val manager = AppWidgetManager.getInstance(context)
    val metrics = context.resources.displayMetrics
    val installed = context.packageManager.getPackageInfo(context.packageName, 0).lastUpdateTime
    val look = "$installed ${metrics.densityDpi} ${context.resources.configuration.fontScale}"
    for (info in manager.getInstalledProvidersForPackage(context.packageName, null)) {
        val (kind, slug) = listedWidgets.find { info.provider.className == "exact.android.ExactWidget_${it.second}" } ?: continue
        val drawn = widgetFile(context, "$kind.preview")
        // Android can lose a preview when the device starts.
        if (info.generatedPreviewCategories and home != 0 && drawn.textOrNull() == look) continue
        val sizes = CELL_WIDTHS.flatMap { width -> CELL_HEIGHTS.map { SizeF(width * info.targetCellWidth, it * info.targetCellHeight) } }
        val views = draw(kind, slug, info.provider, sizes) ?: continue
        if (manager.setWidgetPreview(info.provider, home, views)) replaceFile(drawn, look)
    }
}
