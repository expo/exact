@file:Suppress("NOTHING_TO_INLINE", "UNUSED_PARAMETER")
package exact.android

import android.content.Context

internal const val APP_CODE_DEV = false

/** The app has only the library in its APK. */
internal inline fun editedAppCode(context: Context): String? = null

internal inline fun editedAppCodeLoader(context: Context): Pair<String?, ClassLoader> =
    Pair(null, context.classLoader)

internal typealias PageSlot = Any

internal inline fun keptPage(context: Context): PageSlot? = null

internal inline fun PageSlot.read(): ByteArray? = null

internal inline fun PageSlot.write(handle: Long) {}
