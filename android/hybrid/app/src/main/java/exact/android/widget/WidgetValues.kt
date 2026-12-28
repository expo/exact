package exact.android

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.os.Build
import android.util.Log
import java.io.File
import java.io.IOException

internal const val WIDGET_VALUES = true

/** The values that the app last saved for a kind. */
internal fun widgetFile(context: Context, kind: String) = File(context.filesDir, "exact-widgets/$kind.values")

internal object WidgetValuesNative {
    /** The dated props that `names` gives, `long` when they are too long, or null when they are not ready. */
    @JvmStatic external fun read(handle: Long, names: String): String?
}

/**
 * Saves what the widgets show. The home screen is behind the app, so the values wait until the app
 * leaves the front. Runs on the owner, after each turn there.
 */
internal fun saveWidgetValues(
    context: Context, handle: Long, read: (Long, String) -> String? = WidgetValuesNative::read,
) {
    if (handle == 0L || Build.VERSION.SDK_INT < Build.VERSION_CODES.S) return
    for ((provider, kind, names) in declaredWidgets) {
        val values = names?.let { read(handle, it) } ?: continue
        if (values == "long") {
            Log.w("Exact", "Widget $kind keeps its last values: it takes 256 KiB and 100 dated entries.")
            continue
        }
        val file = widgetFile(context, kind)
        try {
            if (file.exists() && file.readText() == values) continue
            file.parentFile!!.mkdirs()
            val fresh = File(file.path + ".new")
            fresh.writeText(values)
            if (!fresh.renameTo(file)) throw IOException("cannot replace $file")
        } catch (error: IOException) {
            Log.w("Exact", "Widget $kind was not saved: ${error.message}")
            continue
        }
        context.sendBroadcast(Intent().setComponent(ComponentName(context, provider)))
    }
}
