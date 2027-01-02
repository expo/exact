package exact.local.speech_synthesis

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.media.AudioAttributes
import android.media.AudioManager
import android.media.AudioPlaybackConfiguration
import android.os.Build
import exact.android.ExactModuleContext
import kotlin.coroutines.Continuation
import kotlin.coroutines.resume
import kotlin.coroutines.suspendCoroutine

suspend fun speechSynthesisAudioStatus(
    context: ExactModuleContext, emit: suspend (SpeechSynthesisAudioStatus) -> Unit
): SpeechSynthesisAudioStatus {
    val reader = context.reader()
    val monitor = AudioMonitor(checkNotNull(context.androidContext).applicationContext, reader)
    context.onStop { reader.main.post { monitor.stop() } }
    var last = SpeechSynthesisAudioStatus(
        outputVolumeZero = false, secondaryAudioShouldBeSilencedHint = false)
    try {
        while (true) {
            last = suspendCoroutine<SpeechSynthesisAudioStatus?> { next ->
                reader.main.post { monitor.read(next) }
            } ?: return last
            emit(last)
        }
    } finally {
        reader.main.post { monitor.stop() }
    }
}

// Used only on the main looper. None of this needs a permission.
private class AudioMonitor(private val app: Context, private val reader: Reader) : BroadcastReceiver() {
    private val audio = app.getSystemService(AudioManager::class.java)
    private val players = object : AudioManager.AudioPlaybackCallback() {
        override fun onPlaybackConfigChanged(configs: List<AudioPlaybackConfiguration>) = refresh()
    }
    private var watching = false
    private var stopped = false
    private var last: SpeechSynthesisAudioStatus? = null
    private var waiting: Continuation<SpeechSynthesisAudioStatus?>? = null

    fun read(next: Continuation<SpeechSynthesisAudioStatus?>) {
        if (stopped) return next.resume(null)
        if (!watching) {
            watching = true
            // The system sends these for a volume key, a mute and a change of output. The SDK has
            // no names for them.
            val changes = IntentFilter().apply {
                addAction("android.media.VOLUME_CHANGED_ACTION")
                addAction("android.media.STREAM_MUTE_CHANGED_ACTION")
                addAction("android.media.STREAM_DEVICES_CHANGED_ACTION")
            }
            if (Build.VERSION.SDK_INT >= 33) app.registerReceiver(this, changes, Context.RECEIVER_NOT_EXPORTED)
            else app.registerReceiver(this, changes)
            audio.registerAudioPlaybackCallback(players, reader.main)
        }
        waiting = next
        refresh()
    }

    override fun onReceive(context: Context, intent: Intent) = refresh()

    private fun refresh() {
        val next = waiting ?: return
        val status = SpeechSynthesisAudioStatus(
            outputVolumeZero = audio.getStreamVolume(AudioManager.STREAM_MUSIC) == 0,
            secondaryAudioShouldBeSilencedHint = othersPlay())
        if (status == last) return
        last = status
        waiting = null
        next.resume(status)
    }

    /** Android hides which app owns a player, so one player of speech is taken for the reader's own. */
    private fun othersPlay(): Boolean {
        val media = audio.activePlaybackConfigurations.map { it.audioAttributes }
            .filter { it.volumeControlStream == AudioManager.STREAM_MUSIC }
        val own = reader.sounds && media.any { it.contentType == AudioAttributes.CONTENT_TYPE_SPEECH }
        return media.size > if (own) 1 else 0
    }

    fun stop() {
        if (stopped) return
        stopped = true
        if (watching) {
            app.unregisterReceiver(this)
            audio.unregisterAudioPlaybackCallback(players)
        }
        waiting?.resume(null)
        waiting = null
    }
}
