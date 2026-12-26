package exact.android

import android.content.Context
import android.media.AudioFormat
import android.media.MediaCodec
import android.media.MediaExtractor
import android.media.MediaFormat
import android.os.Handler
import android.os.Looper
import android.util.Log
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.coroutines.Continuation
import kotlin.coroutines.resume
import kotlin.coroutines.suspendCoroutine
import kotlin.math.abs
import kotlin.math.ceil

internal const val PLAYBACK_LEVEL = true
private const val PERIOD_MS = 60

/** What the provider of `playbackLevel` asks of the activity. */
interface ExactPlaybackLevels {
    /** Gives the level of the sound with this `id` until the view stops reading it. */
    suspend fun playbackLevel(context: ExactModuleContext, id: String, emit: suspend (Double) -> Unit): Double
}

/** Starts or goes on with a sound, which wakes the readers. */
internal fun Context.soundRuns() = (this as PlaybackLevelActivity).wake()

/** The sounds that a reader can hear. */
private val ExactAudioHost.playing get() =
    if (onScreen) sounds.values.filter { it.started } else emptyList()

private fun MediaExtractor.open(host: ExactAudioHost, sound: ExactAudioHost.Sound) = openSource(
    host.context, sound.path, sound.bundled, ExactAudioHost.TYPES, host.address,
    { file, start, length -> setDataSource(file, start, length) }, { setDataSource(it) }, { setDataSource(host.context, it, null) },
)

open class PlaybackLevelActivity : ShortcutActivity(), ExactPlaybackLevels {
    private val main = Handler(Looper.getMainLooper())
    private val asleep = ArrayList<Continuation<Unit>>(1)

    internal fun wake() {
        for (reader in asleep) main.post { reader.resume(Unit) }
        asleep.clear()
    }

    /** Looks every 60 ms while the app shows and one of its sounds plays. */
    override suspend fun playbackLevel(
        context: ExactModuleContext, id: String, emit: suspend (Double) -> Unit,
    ): Double {
        suspendCoroutine<Unit> { ready -> main.post { ready.resume(Unit) } }
        var stopped = false
        context.onStop {
            stopped = true
            wake()
        }
        var peaks: SoundPeaks? = null
        var last = -1.0
        var time = -1
        var from = 0
        var still = 0
        try {
            while (!stopped) {
                val host = audio
                val playing = host?.playing.orEmpty()
                val sound = playing.firstOrNull { it.id == id }
                // A pause ends an unfinished read and keeps a finished one.
                if (sound?.src != peaks?.src && (sound != null || peaks?.ready == false)) {
                    peaks?.stop()
                    peaks = if (host == null || sound == null) null else SoundPeaks(sound.src) { it.open(host, sound) }
                }
                check(peaks?.failed != true) { "The sound has no level" }
                // A player that waits for its file plays on, but its time stands still.
                val now = sound?.player?.currentPosition ?: -1
                still = if (now == time) still + 1 else 0
                // What lies before a jump is not heard. A player that starts again first gives its
                // old time, so the first look at it finds silence.
                if (time < 0) from = now + 10
                else if (now < time || now > time + 1000) from = now
                time = now
                val level = if (sound == null || !sound.audible || still > 3) 0.0
                    else sound.volume * peaks!!.at(from, now, sound.rate).toDouble()
                if (level != last) emit(level)
                last = level
                suspendCoroutine<Unit> { next ->
                    if (playing.isEmpty()) asleep.add(next)
                    else main.postDelayed({ next.resume(Unit) }, PERIOD_MS.toLong())
                }
            }
        } finally {
            peaks?.stop()
        }
        return 0.0
    }
}

/**
 * The peaks of a sound's file, one for every 10 ms. A thread decodes the file beside its player, as
 * an app reads what its player sends out only with the permission to record.
 */
internal class SoundPeaks(val src: String, private val open: (MediaExtractor) -> Boolean) {
    @Volatile var ready = false
        private set
    @Volatile var failed = false
        private set
    @Volatile private var stopped = false
    // The count is written after the peaks that it counts.
    private var peaks = FloatArray(0)
    @Volatile private var count = 0

    init {
        Thread(::read, "exact-sound-peaks").start()
    }

    fun stop() {
        stopped = true
    }

    /** The highest peak of the 60 ms before a time, or of more of the file at a higher speed. */
    fun at(from: Int, now: Int, rate: Float): Float {
        val end = now / STEP_MS
        val start = end - ceil(PERIOD_MS / STEP_MS * rate).toInt() + 1
        var level = 0f
        for (at in maxOf(start, from / STEP_MS)..minOf(end, count - 1)) {
            level = maxOf(level, peaks[at])
        }
        return minOf(1f, level)
    }

    private fun read() {
        val extractor = MediaExtractor()
        var codec: MediaCodec? = null
        try {
            check(open(extractor))
            val tracks = List(extractor.trackCount, extractor::getTrackFormat)
            val track = tracks.indexOfFirst { it.getString(MediaFormat.KEY_MIME).orEmpty().startsWith("audio/") }
            val format = tracks[track]
            val length = format.getLong(MediaFormat.KEY_DURATION)
            check(length in 1..MAX_US)
            peaks = FloatArray((length / STEP_US).toInt() + 100)
            extractor.selectTrack(track)
            codec = MediaCodec.createDecoderByType(format.getString(MediaFormat.KEY_MIME)!!)
            codec.configure(format, null, null, 0)
            codec.start()
            decode(extractor, codec)
            ready = true
        } catch (e: Exception) {
            // An address can hold a token, so the log does not name the file.
            Log.w("Exact", "a sound has no level ${e.javaClass.simpleName}")
            failed = true
        } finally {
            codec?.release()
            extractor.release()
        }
    }

    private fun decode(extractor: MediaExtractor, codec: MediaCodec) {
        val info = MediaCodec.BufferInfo()
        var fed = false
        while (!stopped) {
            val input = if (fed) -1 else codec.dequeueInputBuffer(WAIT_US)
            if (input >= 0) {
                val size = extractor.readSampleData(codec.getInputBuffer(input)!!, 0)
                fed = size < 0
                if (fed) codec.queueInputBuffer(input, 0, 0, 0, MediaCodec.BUFFER_FLAG_END_OF_STREAM)
                else codec.queueInputBuffer(input, 0, size, extractor.sampleTime, 0)
                extractor.advance()
            }
            val output = codec.dequeueOutputBuffer(info, WAIT_US)
            if (output < 0) continue
            val samples = codec.getOutputBuffer(output)!!
            samples.limit(info.offset + info.size).position(info.offset)
            add(samples.order(ByteOrder.nativeOrder()), info.presentationTimeUs, codec.outputFormat)
            codec.releaseOutputBuffer(output, false)
            if (info.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0) return
        }
    }

    private fun add(samples: ByteBuffer, start: Long, format: MediaFormat) {
        val channels = format.getInteger(MediaFormat.KEY_CHANNEL_COUNT)
        val rate = format.getInteger(MediaFormat.KEY_SAMPLE_RATE)
        // The platform decodes to 16-bit integers unless the format says otherwise.
        val floats = format.containsKey(MediaFormat.KEY_PCM_ENCODING) &&
            format.getInteger(MediaFormat.KEY_PCM_ENCODING) == AudioFormat.ENCODING_PCM_FLOAT
        var frame = 0L
        while (samples.remaining() >= channels * if (floats) 4 else 2) {
            var peak = 0f
            repeat(channels) { peak = maxOf(peak, abs(if (floats) samples.float else samples.short / 32768f)) }
            val at = ((start + frame++ * 1_000_000 / rate) / STEP_US).toInt()
            if (at !in peaks.indices) continue
            peaks[at] = maxOf(peaks[at], peak)
            if (at >= count) count = at + 1
        }
    }

    private companion object {
        const val STEP_MS = 10
        const val STEP_US = 10_000L
        const val MAX_US = 600_000_000L
        const val WAIT_US = 10_000L
    }
}
