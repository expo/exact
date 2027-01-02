package android.media

import android.os.Handler

class AudioAttributes(val volumeControlStream: Int, val contentType: Int) {
    companion object {
        const val CONTENT_TYPE_SPEECH = 1
        const val CONTENT_TYPE_MUSIC = 2
    }
}

class AudioPlaybackConfiguration(val audioAttributes: AudioAttributes)

/** A phone with a media volume and the players of every app. */
class AudioManager {
    abstract class AudioPlaybackCallback {
        abstract fun onPlaybackConfigChanged(configs: List<AudioPlaybackConfiguration>)
    }

    var volume = 5
    val callbacks = mutableListOf<AudioPlaybackCallback>()
    var activePlaybackConfigurations = listOf<AudioPlaybackConfiguration>()

    fun getStreamVolume(stream: Int) = if (stream == STREAM_MUSIC) volume else 7
    fun registerAudioPlaybackCallback(callback: AudioPlaybackCallback, handler: Handler) {
        callbacks.add(callback)
    }
    fun unregisterAudioPlaybackCallback(callback: AudioPlaybackCallback) = check(callbacks.remove(callback))

    fun play(vararg players: AudioAttributes) {
        activePlaybackConfigurations = players.map(::AudioPlaybackConfiguration)
        callbacks.toList().forEach { it.onPlaybackConfigChanged(activePlaybackConfigurations) }
    }

    companion object {
        const val STREAM_MUSIC = 3
        const val STREAM_ACCESSIBILITY = 10
    }
}
