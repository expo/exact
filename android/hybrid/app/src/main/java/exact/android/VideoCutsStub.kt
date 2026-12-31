@file:Suppress("UNUSED_PARAMETER")

package exact.android

import android.content.Context
import android.media.MediaPlayer

internal const val VIDEO_CUTS = false

internal fun cutPlayer(): MediaPlayer = error("Video cuts are absent")
internal fun MediaPlayer.cutEnd(length: Int) = length
internal fun MediaPlayer.cutPosition() = currentPosition
internal fun MediaPlayer.finishAfterSeek(done: () -> Unit) = Unit
internal fun MediaPlayer.finishCuts() = Unit
internal fun MediaPlayer.prepareCuts(
    context: Context, source: String, bundled: Boolean, list: String, boundary: (Int) -> Unit, failed: () -> Unit,
) = Unit
