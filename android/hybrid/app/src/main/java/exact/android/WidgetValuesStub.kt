@file:Suppress("NOTHING_TO_INLINE", "UNUSED_PARAMETER")
package exact.android

import android.content.Context

internal const val WIDGET_VALUES = false

internal inline fun saveWidgetValues(context: Context, handle: Long) {}

internal inline fun readPlacedWidgets(context: Context, handle: Long, now: Long) = false

internal inline fun previewWidgets(context: Context) {}
