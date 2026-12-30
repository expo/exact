@file:Suppress("UNUSED_PARAMETER")

package exact.android

import android.content.Context

internal const val VIDEO_START = false

internal fun startVideo(
    context: Context, source: String, width: Int, height: Int, fit: Int, ready: (String) -> Unit,
) = Unit
