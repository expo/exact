package exact.android

import android.content.Context
import android.media.MediaCodec
import android.media.MediaExtractor
import android.media.MediaFormat
import android.media.MediaMuxer
import android.media.MediaPlayer
import android.media.PlaybackParams
import android.os.Handler
import android.os.Looper
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.nio.ByteBuffer
import kotlin.math.ceil
import kotlin.math.roundToLong

internal const val VIDEO_CUTS = true

/** Source and preview clocks in microseconds. Both ends are exclusive. */
internal data class Cut(val start: Long, val end: Long, val offset: Long) {
    val limit get() = offset + end - start
}

internal fun cuts(list: String): List<Cut> {
    var offset = 0L
    var last = 0L
    fun time(s: String): Long {
        require(s.all { it in "0123456789.+-eE" })
        val t = s.toDouble()
        require(t >= 0 && t <= Int.MAX_VALUE / 1000.0)
        return (t * 1_000_000).roundToLong()
    }
    return list.split(',').map {
        val start = time(it.substringBefore(':'))
        val end = time(it.substringAfter(':'))
        require(start >= last && end > start)
        last = end
        Cut(start, end, offset).also { cut -> offset = cut.limit }
    }
}

internal class CutClock(private val parts: List<Cut>, private val boundary: (Int) -> Unit) {
    private var index = 0
    val end get() = (parts.last().end / 1000).toInt()

    fun source(ms: Int): Int {
        val t = ms * 1000L
        // A seek to a join can land a fraction of a frame early.
        for (i in index..parts.lastIndex) {
            val cut = parts[i]
            if (t < cut.limit) return ((cut.start + (t - cut.offset).coerceAtLeast(0)) / 1000).toInt()
        }
        return end
    }

    fun seek(ms: Long): Long {
        val t = ms * 1000
        index = parts.indexOfFirst { t < it.end }.let { if (it < 0) parts.lastIndex else it }
        val cut = parts[index]
        return (cut.offset + t.coerceIn(cut.start, cut.end) - cut.start) / 1000
    }

    fun advance(ms: Int): Long? {
        val t = ms * 1000L
        while (index < parts.lastIndex && t >= parts[index].limit) {
            boundary((parts[index++].end / 1000).toInt())
        }
        return if (index < parts.lastIndex) (parts[index].limit - t) / 1000 else null
    }
}

/** Copy compressed samples once. The player never changes file at a join. */
internal fun MediaExtractor.compose(output: FileOutputStream, parts: List<Cut>): Int {
    fun track(prefix: String) = (0 until trackCount).firstOrNull {
        getTrackFormat(it).getString(MediaFormat.KEY_MIME)?.startsWith(prefix) == true
    }
    val video = requireNotNull(track("video/"))
    val audio = track("audio/")
    val format = getTrackFormat(video)
    val length = format.getLong(MediaFormat.KEY_DURATION)
    require(parts.last().end <= length)
    val mux = MediaMuxer(output.fd, MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4)
    try {
        if (format.containsKey(MediaFormat.KEY_ROTATION)) mux.setOrientationHint(format.getInteger(MediaFormat.KEY_ROTATION))
        val picture = mux.addTrack(format)
        val sound = audio?.let { mux.addTrack(getTrackFormat(it)) }
        selectTrack(video)
        audio?.let { selectTrack(it) }
        mux.start()
        val info = MediaCodec.BufferInfo()
        var buffer = ByteBuffer.allocateDirect(65536)
        var previous = -1L
        var heard = -1L
        for (cut in parts) {
            // Decimal seconds and a track's time base can round a keyframe 1 µs apart.
            seekTo(cut.start + 1, MediaExtractor.SEEK_TO_PREVIOUS_SYNC)
            var first = true
            var silent = true
            while (sampleTrackIndex >= 0 && sampleTime < cut.end - 1) {
                if (Thread.currentThread().isInterrupted) throw InterruptedException()
                val videoSample = sampleTrackIndex == video
                if (sampleTime >= cut.start - 1) {
                    val time = if (sampleTime <= cut.start + 1) cut.start else sampleTime
                    val pts = cut.offset + time - cut.start
                    val sync = sampleFlags and MediaExtractor.SAMPLE_FLAG_SYNC != 0
                    if (videoSample) {
                        require(!first || sync && time == cut.start)
                        require(pts > previous)
                        previous = pts
                        first = false
                    } else {
                        require(pts > heard)
                        heard = pts
                        silent = false
                    }
                    require(sampleSize in 1..16_777_216L)
                    if (sampleSize > buffer.capacity()) buffer = ByteBuffer.allocateDirect(sampleSize.toInt())
                    buffer.clear()
                    val size = readSampleData(buffer, 0)
                    require(size > 0)
                    info.set(0, size, pts, if (sync) MediaCodec.BUFFER_FLAG_KEY_FRAME else 0)
                    mux.writeSampleData(if (videoSample) picture else requireNotNull(sound), buffer, info)
                }
                if (!advance()) break
            }
            require(!first && (audio == null || !silent))
        }
        mux.stop()
    } finally {
        mux.release()
    }
    return (length / 1000).toInt()
}

internal fun cutPlayer(): MediaPlayer = Preview()

internal fun MediaPlayer.prepareCuts(
    context: Context, source: String, bundled: Boolean, list: String, boundary: (Int) -> Unit, failed: () -> Unit,
) = (this as Preview).openCuts(context, source, bundled, list, boundary, failed)

internal fun MediaPlayer.cutEnd(length: Int) = (this as? Preview)?.end ?: length

internal fun MediaPlayer.cutPosition() = (this as? Preview)?.positionForReport() ?: currentPosition

internal fun MediaPlayer.finishCuts() {
    (this as? Preview)?.finish()
}

internal fun MediaPlayer.finishAfterSeek(done: () -> Unit) {
    (this as Preview).afterSeek = done
}

private class Preview : MediaPlayer(), Runnable {
    private val main = Handler(Looper.getMainLooper())
    private var worker: Thread? = null
    private lateinit var clock: CutClock
    private var length = 0
    var afterSeek: (() -> Unit)? = null
    val end get() = clock.end

    fun openCuts(context: Context, source: String, bundled: Boolean, list: String, report: (Int) -> Unit, failed: () -> Unit) {
        worker = Thread {
            val thread = Thread.currentThread()
            try {
                val plan = cuts(list)
                val file = File.createTempFile("preview", ".mp4", context.cacheDir)
                try {
                    val reader = MediaExtractor()
                    val duration = try {
                        require(openSource(context, source, bundled, ".mp4 .m4v", { it },
                            { reader.setDataSource(it.fileDescriptor, it.startOffset, it.length) },
                            { reader.setDataSource(it) }, { error("Expected a local file") }))
                        FileOutputStream(file).use { reader.compose(it, plan) }
                    } finally {
                        reader.release()
                    }
                    val input = FileInputStream(file)
                    val posted = main.post {
                        input.use {
                            if (worker === thread) try {
                                clock = CutClock(plan, report)
                                length = duration
                                setDataSource(it.fd)
                                prepareAsync()
                            } catch (_: Exception) {
                                failed()
                            }
                        }
                    }
                    if (!posted) input.close()
                } finally {
                    file.delete()
                }
            } catch (_: Exception) {
                main.post { if (worker === thread) failed() }
            }
        }.also { it.start() }
    }

    override fun getDuration() = length

    // MediaPlayer also queries the position in its constructor.
    override fun getCurrentPosition(): Int {
        val ms = super.getCurrentPosition()
        return if (::clock.isInitialized) clock.source(ms) else ms
    }

    // A time update can reach the next cut before the boundary timer runs.
    fun positionForReport(): Int {
        val ms = super.getCurrentPosition()
        clock.advance(ms)
        return clock.source(ms)
    }

    override fun seekTo(ms: Long, mode: Int) {
        main.removeCallbacks(this)
        afterSeek = null
        super.seekTo(clock.seek(ms), mode)
    }

    override fun setOnSeekCompleteListener(listener: OnSeekCompleteListener?) {
        super.setOnSeekCompleteListener { player ->
            listener?.onSeekComplete(player)
            val done = afterSeek
            afterSeek = null
            done?.invoke()
            if (worker != null && isPlaying) schedule()
        }
    }

    private fun schedule() {
        main.removeCallbacks(this)
        main.post(this)
    }

    override fun start() {
        super.start()
        schedule()
    }

    override fun setPlaybackParams(params: PlaybackParams) {
        super.setPlaybackParams(params)
        schedule()
    }

    override fun run() {
        if (worker == null) return
        val position: Int
        val rate: Float
        try {
            position = super.getCurrentPosition()
            rate = playbackParams.speed
        } catch (_: IllegalStateException) {
            // The error callback releases the player.
            return
        }
        if (rate <= 0f) return
        val left = clock.advance(position) ?: return
        main.postDelayed(this, ceil(left / rate).toLong().coerceIn(8, 100))
    }

    fun finish() {
        main.removeCallbacks(this)
        clock.advance(Int.MAX_VALUE)
    }

    override fun pause() {
        main.removeCallbacks(this)
        super.pause()
    }

    override fun release() {
        main.removeCallbacks(this)
        afterSeek = null
        worker?.interrupt()
        worker = null
        super.release()
    }
}
