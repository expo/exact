@file:Suppress("UNUSED_PARAMETER")

package exact.android

import android.content.Context
import android.media.MediaPlayer

internal const val VIDEO_START = false

internal fun startPlayer(): MediaPlayer = error("Video start is absent")

internal fun MediaPlayer.startVideo(
    context: Context, source: String, width: Int, height: Int, fit: Int, ready: (String) -> Unit,
) = Unit
