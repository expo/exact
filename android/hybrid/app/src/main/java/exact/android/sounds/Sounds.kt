package exact.android

import android.content.Context
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.os.Bundle
import android.os.Handler
import android.os.HandlerThread
import android.os.SystemClock
import android.util.Log
import java.io.IOException
import java.util.concurrent.atomic.AtomicBoolean

internal const val SOUND_COMMANDS = true

internal object SoundNative {
    /**
     * The operations of the last turns. [now] is `System.nanoTime()`, or 0 while nothing can sound.
     * [ended] says that Android took the output away, and the voices with it, since the last call.
     */
    @JvmStatic external fun take(handle: Long, now: Long, ended: Boolean): ByteArray?
    @JvmStatic external fun files(handle: Long): Array<String>
}

/** The mixer and its AAudio stream (`android/sound`). One thread calls it. */
internal object SoundOutput {
    init { System.loadLibrary("exact_sound") }

    @JvmStatic external fun open(files: Array<ByteArray>): Long
    /** Opens the stream. Throws [IllegalStateException] if Android has none. */
    @JvmStatic external fun start(output: Long, usage: Int)
    @JvmStatic external fun send(output: Long, operations: ByteArray): Boolean
    @JvmStatic external fun busy(output: Long): Boolean
    @JvmStatic external fun failed(output: Long): Boolean
    @JvmStatic external fun dropped(output: Long): Int
    /** Closes the stream. The next one goes on with the voices unless [end] is set. */
    @JvmStatic external fun stop(output: Long, end: Boolean)
    @JvmStatic external fun close(output: Long)
}

/** Plays the sounds of one window (LLP 1096 D9). */
open class SoundActivity : MotionActivity() {
    internal lateinit var sounds: SoundPlayer

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        sounds = SoundPlayer(this)
    }

    override fun onStart() {
        super.onStart()
        sounds.visible = true
    }

    override fun onStop() {
        sounds.visible = false
        sounds.interrupt()
        super.onStop()
    }

    override fun onDestroy() {
        sounds.close()
        super.onDestroy()
    }
}

/** The owner's turn empties the engine's queue even while nothing can sound. */
internal fun ExactActivity.drainSounds(handle: Long) = sounds.drain(handle)

internal class SoundPlayer(private val context: Context) {
    @Volatile var visible = false
    private val ended = AtomicBoolean()
    private var loaded = false

    // The rest belongs to this thread.
    private val thread = HandlerThread("ExactSound").apply { start() }
    private val handler = Handler(thread.looper)
    private var output = 0L
    private var open = false
    private var quietSince = 0L
    private val audio = context.getSystemService(AudioManager::class.java)
    private var focus: AudioFocusRequest? = null
    private val tick = Runnable { watch() }

    /** Runs on the owner. */
    fun drain(handle: Long) {
        if (!loaded) {
            loaded = true
            val files = SoundNative.files(handle)
            handler.post { load(files) }
        }
        val operations = SoundNative.take(handle, if (visible) System.nanoTime() else 0L, ended.getAndSet(false))
            ?: return
        handler.post { send(operations) }
    }

    /** Ends every voice and closes the stream. */
    fun interrupt() {
        ended.set(true)
        handler.post { finish() }
    }

    fun close() {
        handler.post {
            finish()
            SoundOutput.close(output)
        }
        thread.quitSafely()
    }

    private fun load(files: Array<String>) {
        output = SoundOutput.open(Array(files.size) { index ->
            try {
                context.assets.open("app_assets/${files[index].removePrefix("assets/")}").use { it.readBytes() }
            } catch (error: IOException) {
                Log.w("Exact", "Sound not loaded: ${files[index]}", error)
                ByteArray(0)
            }
        })
    }

    private fun send(operations: ByteArray) {
        if (!visible) return
        // A record starts with its kind. Only a hit needs a stream.
        val hit = (operations.indices step RECORD).any { operations[it] == PLAY }
        if (!open && !hit) return
        if (hit && SOUND_SESSION == "playback" && !holdFocus()) {
            Log.w("Exact", "Sound dropped: Android refused the audio focus")
            return interrupt()
        }
        if (!SoundOutput.send(output, operations)) Log.w("Exact", "Sound dropped: too many at once")
        if (!open) start()
    }

    private fun start() {
        try {
            SoundOutput.start(output, USAGE)
            open = true
            quietSince = 0L
            handler.postDelayed(tick, WATCH_MS)
        } catch (error: IllegalStateException) {
            Log.w("Exact", "Sound dropped: ${error.message}")
            interrupt()
        }
    }

    private fun watch() {
        val dropped = SoundOutput.dropped(output)
        if (dropped > 0) Log.w("Exact", "Sound dropped: $dropped came too late")
        if (SoundOutput.failed(output)) {
            // The device changed, as it does when headphones connect.
            SoundOutput.stop(output, false)
            open = false
            return start()
        }
        val now = SystemClock.uptimeMillis()
        if (SoundOutput.busy(output)) {
            quietSince = 0L
        } else {
            releaseFocus()
            if (quietSince == 0L) quietSince = now
            if (now - quietSince >= QUIET_MS) return finish()
        }
        handler.postDelayed(tick, WATCH_MS)
    }

    private fun finish() {
        handler.removeCallbacks(tick)
        if (output != 0L) SoundOutput.stop(output, true)
        open = false
        releaseFocus()
    }

    private fun holdFocus(): Boolean {
        if (focus != null) return true
        // The app's own audio plays on under a sound.
        val gain = if (BACKGROUND_AUDIO) AudioManager.AUDIOFOCUS_GAIN_TRANSIENT_MAY_DUCK
        else AudioManager.AUDIOFOCUS_GAIN_TRANSIENT
        val request = AudioFocusRequest.Builder(gain)
            .setAudioAttributes(AudioAttributes.Builder().setUsage(USAGE)
                .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION).build())
            .setOnAudioFocusChangeListener({ change ->
                // Android lowers the volume by itself for a short sound of another app.
                if (change < 0 && change != AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK) interrupt()
            }, handler)
            .build()
        if (audio.requestAudioFocus(request) != AudioManager.AUDIOFOCUS_REQUEST_GRANTED) return false
        focus = request
        return true
    }

    private fun releaseFocus() {
        focus?.let(audio::abandonAudioFocusRequest)
        focus = null
    }
}

private val USAGE = if (SOUND_SESSION == "ambient") AudioAttributes.USAGE_ASSISTANCE_SONIFICATION
else AudioAttributes.USAGE_MEDIA
/** The bytes and the kinds of `android/sound/src/mixer.rs`. */
private const val RECORD = 56
private const val PLAY: Byte = 1
private const val WATCH_MS = 250L
private const val QUIET_MS = 5_000L
