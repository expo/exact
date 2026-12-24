package exact.android

import android.content.Context
import android.media.MediaPlayer

internal const val BACKGROUND_VIDEO = false

internal open class StoryHost {
    fun owns(player: MediaPlayer?) = false
    fun claim(context: Context, player: MediaPlayer, transport: (Boolean) -> Unit) = false
    fun publish(context: Context, player: MediaPlayer, spec: ExactVideoHost.VideoSpec, playing: Boolean) {}
    fun releaseStory(player: MediaPlayer?) {}
}
