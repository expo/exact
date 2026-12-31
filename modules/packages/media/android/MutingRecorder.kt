package exact.modules.exact_media

import android.annotation.SuppressLint
import android.app.Activity
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioRecord
import android.media.AudioTimestamp
import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaFormat
import android.media.MediaMuxer
import android.media.MediaRecorder
import android.os.Handler
import android.util.Size
import android.view.Surface
import exact.android.ExactModuleContext
import java.io.File
import java.nio.ByteBuffer
import java.util.concurrent.Executor

private const val RATE = 48_000
private const val SECOND = 1_000_000L

internal suspend fun VideoProvider.setVideoRecordingMuted(context: ExactModuleContext, muted: Boolean) {
    val take = checkNotNull(current) { VideoProvider.NOT_RECORDING }
    onThread { checkNotNull(take.activeRecorder) { VideoProvider.NOT_RECORDING }.mute(muted) }
}

/** Both encoders run on the camera handler. Only the first picture waits for the AAC format. */
internal class MovieRecorder(
    activity: Activity, private val thread: Handler, private val end: () -> Unit, private val fail: (Exception) -> Unit,
) {
    private lateinit var microphone: AudioRecord
    private lateinit var muxer: MediaMuxer
    private lateinit var video: MediaCodec
    private lateinit var audio: MediaCodec
    lateinit var surface: Surface
        private set
    private var pictures = -1
    private var sound = -1
    private var writing = false
    private var firstUs = -1L
    private var limitUs = 0L
    private var frames = 0L
    private var read = 0L
    private val gate = MovieSound()
    private var pending = 0
    private var atFrame = 0L
    private val stamp = AudioTimestamp()
    private val pcm = ShortArray(1024)
    private val info = MediaCodec.BufferInfo()
    private val timeout = Runnable { end() }

    @SuppressLint("MissingPermission")
    fun prepare(
        size: Size, rate: Int, bits: Int, rotation: Int, limit: Int, file: File,
        answers: Executor, listener: AudioManager.AudioRecordingCallback,
    ) {
        limitUs = limit * 1000L
        muxer = MediaMuxer(file.path, MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4)
        muxer.setOrientationHint(rotation)
        video = MediaCodec.createEncoderByType(MediaFormat.MIMETYPE_VIDEO_AVC)
        val picture = MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, size.width, size.height)
        picture.setInteger(MediaFormat.KEY_COLOR_FORMAT, MediaCodecInfo.CodecCapabilities.COLOR_FormatSurface)
        picture.setInteger(MediaFormat.KEY_FRAME_RATE, rate)
        picture.setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 1)
        picture.setInteger(MediaFormat.KEY_BIT_RATE, bits)
        video.configure(picture, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
        surface = video.createInputSurface()
        audio = MediaCodec.createEncoderByType(MediaFormat.MIMETYPE_AUDIO_AAC)
        val format = MediaFormat.createAudioFormat(MediaFormat.MIMETYPE_AUDIO_AAC, RATE, 1)
        format.setInteger(MediaFormat.KEY_AAC_PROFILE, MediaCodecInfo.CodecProfileLevel.AACObjectLC)
        format.setInteger(MediaFormat.KEY_BIT_RATE, 128_000)
        audio.configure(format, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
        microphone = AudioRecord(
            MediaRecorder.AudioSource.CAMCORDER, RATE, AudioFormat.CHANNEL_IN_MONO,
            AudioFormat.ENCODING_PCM_16BIT, RATE * 2 * 3,
        )
        microphone.registerAudioRecordingCallback(answers, listener)
    }

    fun start(pictures: () -> Unit) {
        video.start()
        audio.start()
        microphone.startRecording()
        check(microphone.recordingState == AudioRecord.RECORDSTATE_RECORDING)
        pictures()
        thread.post(pump)
        thread.postDelayed(timeout, limitUs / 1000)
    }

    fun mute(muted: Boolean) = gate.setMuted(muted, System.nanoTime())

    private val pump = object : Runnable {
        override fun run() {
            try {
                drain(video)
                if (firstUs >= 0) {
                    for (packet in 0 until 16) if (!feed()) break
                    drain(audio)
                }
                thread.postDelayed(this, 10)
            } catch (error: Exception) {
                fail(error)
            }
        }
    }

    private var input = -1
    private fun feed(): Boolean {
        if (frames * SECOND / RATE >= limitUs) return false
        if (input < 0) input = audio.dequeueInputBuffer(0)
        if (input < 0) return false
        if (pending == 0) {
            pending = microphone.read(pcm, 0, pcm.size, AudioRecord.READ_NON_BLOCKING)
            check(pending >= 0) { "Unavailable: microphone read failed ($pending)" }
            if (pending == 0) return false
            val timed = microphone.getTimestamp(stamp, AudioTimestamp.TIMEBASE_MONOTONIC) == AudioRecord.SUCCESS
            val startNs = stamp.nanoTime + (read - stamp.framePosition) * 1_000_000_000L / RATE
            read += pending
            // Map the first sample to the picture clock. Small clock jitter must not splice the signal.
            val offset = (startNs / 1000 - firstUs) * RATE / SECOND
            atFrame = if (timed && kotlin.math.abs(offset - frames) > RATE / 100) offset else frames
            gate.silence(pcm, pending, if (timed) startNs else null)
        }
        val buffer = checkNotNull(audio.getInputBuffer(input))
        buffer.clear()
        val samples = buffer.order(java.nio.ByteOrder.nativeOrder()).asShortBuffer()
        val count: Int
        if (atFrame > frames) {
            count = minOf(atFrame - frames, pcm.size.toLong()).toInt()
            repeat(count) { samples.put(0) }
        } else {
            val skip = minOf(frames - atFrame, pending.toLong()).toInt()
            count = pending - skip
            pending = 0
            if (count == 0) return true
            samples.put(pcm, skip, count)
        }
        audio.queueInputBuffer(input, 0, count * 2, frames * SECOND / RATE, 0)
        frames += count
        input = -1
        return true
    }

    private var held = -1
    private val first = MediaCodec.BufferInfo()

    private fun drain(codec: MediaCodec, until: Long = 0) {
        val picture = codec === video
        while (true) {
            if (picture && held >= 0 && !writing) return
            if (until != 0L) check(System.nanoTime() < until) { "Unavailable: encoder did not finish" }
            val index = codec.dequeueOutputBuffer(info, if (until == 0L) 0 else 10_000)
            if (index == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                val track = muxer.addTrack(codec.outputFormat)
                if (picture) pictures = track else sound = track
                if (pictures >= 0 && sound >= 0) {
                    muxer.start()
                    writing = true
                    if (held >= 0) {
                        write(video, held, first)
                        held = -1
                    }
                }
            } else if (index >= 0) {
                if (info.size > 0 && info.flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG == 0) {
                    if (picture && firstUs < 0) firstUs = info.presentationTimeUs
                    if (picture) info.presentationTimeUs -= firstUs
                    if (!writing) {
                        held = index
                        first.set(info.offset, info.size, info.presentationTimeUs, info.flags)
                        return
                    }
                    write(codec, index, info)
                } else codec.releaseOutputBuffer(index, false)
                if (info.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0) return
            } else if (until == 0L) return
        }
    }

    private fun write(codec: MediaCodec, index: Int, sample: MediaCodec.BufferInfo) {
        if (sample.presentationTimeUs in 0 until limitUs) {
            val track = if (codec === video) pictures else sound
            muxer.writeSampleData(track, checkNotNull(codec.getOutputBuffer(index)), sample)
        }
        codec.releaseOutputBuffer(index, false)
    }

    fun stop() {
        val stopUs = System.nanoTime() / 1000
        val until = System.nanoTime() + 10_000_000_000L
        drain(video)
        check(firstUs >= 0) { "Unavailable: no picture" }
        limitUs = minOf(limitUs, stopUs - firstUs)
        while (true) {
            check(System.nanoTime() < until) { "Unavailable: audio encoder did not finish" }
            drain(audio)
            if (input < 0) input = audio.dequeueInputBuffer(10_000)
            if (input >= 0 && (frames * SECOND / RATE >= limitUs || !feed())) break
        }
        microphone.stop()
        val duration = minOf(limitUs, frames * SECOND / RATE)
        check(duration > 0) { "Unavailable: no sound" }
        audio.queueInputBuffer(input, 0, 0, duration, MediaCodec.BUFFER_FLAG_END_OF_STREAM)
        drain(audio, until)
        check(writing) { "Unavailable: no sound" }
        limitUs = duration
        video.signalEndOfInputStream()
        drain(video, until)
        // A zero-size end sample gives the last picture and AAC packet the same end time.
        info.set(0, 0, duration, MediaCodec.BUFFER_FLAG_END_OF_STREAM)
        val empty = ByteBuffer.allocateDirect(0)
        for (track in listOf(pictures, sound)) muxer.writeSampleData(track, empty, info)
        muxer.stop()
    }

    fun release() {
        thread.removeCallbacks(pump)
        thread.removeCallbacks(timeout)
        if (::microphone.isInitialized) microphone.release()
        if (::surface.isInitialized) surface.release()
        if (::video.isInitialized) video.release()
        if (::audio.isInitialized) audio.release()
        // A failed encoder can leave an incomplete track that the muxer refuses to finalize.
        if (::muxer.isInitialized) runCatching { muxer.release() }
    }
}

/** A queued packet can cross either edge of a mute, including after the user has restored sound. */
internal class MovieSound {
    private val changes = java.util.ArrayDeque<Long>()
    private var silent = false
    private var requested = false
    private var latest = Long.MIN_VALUE

    fun setMuted(muted: Boolean, now: Long) {
        if (requested == muted) return
        requested = muted
        changes.addLast(now)
    }

    fun silence(samples: ShortArray, count: Int, start: Long?) {
        if (start == null || start <= latest) {
            if (silent || changes.isNotEmpty() || latest != Long.MIN_VALUE) samples.fill(0)
            return
        }
        latest = start
        while (changes.isNotEmpty() && changes.first <= start) {
            silent = !silent
            changes.removeFirst()
        }
        val end = start + (count * 1_000_000_000L + RATE - 1) / RATE
        if (silent || changes.isNotEmpty() && changes.first < end) samples.fill(0)
    }
}
