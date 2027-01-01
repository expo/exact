package android.media

import android.content.Context
import android.net.Uri
import java.io.FileDescriptor
import java.io.FileOutputStream
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.Collections
import java.util.concurrent.CountDownLatch

/**
 * A file whose packets hold samples. Its last channel has one of the `peaks` for every 10 ms, and
 * the first is silent. Without `seconds` it is a live stream. An `endless` file repeats itself.
 * A `shift` in microseconds moves its packets.
 */
class Pcm(
    val peaks: List<Float>,
    val floats: Boolean = false,
    val seconds: Double? = peaks.size / 100.0,
    val endless: Boolean = false,
    val shift: Long = 0,
) {
    val rate = 8000
    val channels = 2
    val size = if (floats) 4 else 2

    fun packet(at: Int) = ByteBuffer.allocate(rate / 100 * channels * size).order(ByteOrder.nativeOrder()).also {
        for (frame in 0 until rate / 100) for (channel in 1..channels) {
            val value = if (channel < channels) 0f else if (frame % 2 == 0) peaks[at] else -peaks[at]
            if (floats) it.putFloat(value) else it.putShort((value * 32767).toInt().toShort())
        }
        it.flip()
    }

    companion object {
        val files = HashMap<String, Pcm>()
    }
}

class MediaFormat(private val fields: Map<String, Any>) {
    fun containsKey(key: String) = key in fields
    fun getString(key: String) = fields[key] as String?
    fun getInteger(key: String) = fields.getValue(key) as Int
    fun getLong(key: String) = fields.getValue(key) as Long

    companion object {
        const val KEY_ROTATION = "rotation-degrees"
        const val KEY_MIME = "mime"
        const val KEY_DURATION = "durationUs"
        const val KEY_CHANNEL_COUNT = "channel-count"
        const val KEY_SAMPLE_RATE = "sample-rate"
        const val KEY_PCM_ENCODING = "pcm-encoding"
    }
}

class AudioFormat {
    companion object { const val ENCODING_PCM_FLOAT = 4 }
}

class MediaExtractor {
    private lateinit var file: Pcm
    private var packet = 0
    @Volatile var released = false
    @Volatile var context: Context? = null

    init { made.add(this) }

    // A local movie has a pair of picture and sound samples every half second.
    fun setDataSource(file: FileDescriptor) = check(file.valid())
    fun seekTo(time: Long, mode: Int) {
        check(mode == SEEK_TO_PREVIOUS_SYNC)
        packet = (time / 1_000_000).toInt() * 4
    }
    val sampleTrackIndex get() = if (packet < 40) packet % 2 else -1
    val sampleSize get() = 1L
    val sampleFlags get() = if (packet % 4 == 0) SAMPLE_FLAG_SYNC else 0
    fun setDataSource(file: FileDescriptor, start: Long, length: Long): Unit = error("no bundled sounds")
    fun setDataSource(context: Context, uri: Uri, headers: Map<String, String>?) {
        this.context = context
        answer?.await()
        file = Pcm.files.getValue(uri.toString())
    }
    val trackCount = 2
    fun getTrackFormat(index: Int) = MediaFormat(
        if (index == 0) mapOf(MediaFormat.KEY_MIME to "video/avc", MediaFormat.KEY_DURATION to 10_000_000L) else buildMap {
            put(MediaFormat.KEY_MIME, "audio/raw")
            if (::file.isInitialized) file.seconds?.let { put(MediaFormat.KEY_DURATION, (it * 1_000_000).toLong()) }
        },
    )
    fun selectTrack(index: Int) = check(!::file.isInitialized || index == 1)
    fun readSampleData(buffer: ByteBuffer, start: Int): Int {
        if (!::file.isInitialized) {
            buffer.put(start, packet.toByte())
            return 1
        }
        if (packet >= file.peaks.size) return -1
        buffer.position(start)
        val bytes = file.packet(packet)
        val size = bytes.remaining()
        buffer.put(bytes)
        return size
    }
    val sampleTime get() = if (::file.isInitialized) packet * 10_000L + file.shift else packet / 2 * 500_000L
    fun advance(): Boolean {
        packet++
        if (::file.isInitialized && file.endless) packet %= file.peaks.size
        return true
    }
    fun release() { released = true }

    companion object {
        const val SAMPLE_FLAG_SYNC = 1
        const val SEEK_TO_PREVIOUS_SYNC = 0
        val made: MutableList<MediaExtractor> = Collections.synchronizedList(ArrayList())
        /** What a web address waits for. */
        @Volatile var answer: CountDownLatch? = null
    }
}

/** Leave the sample numbers in the file the player opens. */
class MediaMuxer(fd: FileDescriptor, format: Int) {
    object OutputFormat { const val MUXER_OUTPUT_MPEG_4 = 0 }
    private val output = FileOutputStream(fd)
    private var count = 0
    fun setOrientationHint(degrees: Int) {}
    fun addTrack(format: MediaFormat) = if (format.getString(MediaFormat.KEY_MIME) == "video/avc") 0 else 1
    fun start() {}
    fun writeSampleData(track: Int, data: ByteBuffer, info: MediaCodec.BufferInfo) {
        check(track == count % 2 && info.size == 1)
        check(kotlin.math.abs(info.presentationTimeUs - count / 2 * 500_000L) <= 1)
        output.write(data.get(info.offset).toInt())
        count++
    }
    fun stop() { output.flush() }
    fun release() { output.close() }
}

/** Hands each packet on, after a change of format and with the pauses of a real decoder. */
class MediaCodec {
    class BufferInfo {
        @JvmField var offset = 0
        @JvmField var size = 0
        @JvmField var presentationTimeUs = 0L
        @JvmField var flags = 0
        fun set(offset: Int, size: Int, time: Long, flags: Int) {
            this.offset = offset
            this.size = size
            presentationTimeUs = time
            this.flags = flags
        }
    }

    private class Packet(val size: Int, val time: Long, val flags: Int)

    private val buffer = ByteBuffer.allocateDirect(4096)
    private var packet: Packet? = null
    private var turn = 0

    fun configure(format: MediaFormat, surface: Any?, crypto: Any?, flags: Int) {}
    fun start() {}
    fun dequeueInputBuffer(timeoutUs: Long) = if (packet == null) 0 else -1
    fun getInputBuffer(index: Int): ByteBuffer? = buffer.apply { clear() }
    fun queueInputBuffer(index: Int, offset: Int, size: Int, time: Long, flags: Int) { packet = Packet(size, time, flags) }

    fun dequeueOutputBuffer(info: BufferInfo, timeoutUs: Long): Int {
        if (++turn == 1) return INFO_OUTPUT_FORMAT_CHANGED
        val next = packet.takeIf { turn % 3 != 0 } ?: return -1
        info.size = next.size
        info.presentationTimeUs = next.time
        info.flags = next.flags
        return 0
    }

    val outputFormat: MediaFormat get() {
        val file = Pcm.files.values.first { it.floats == floats }
        return MediaFormat(
            buildMap {
                put(MediaFormat.KEY_CHANNEL_COUNT, file.channels)
                put(MediaFormat.KEY_SAMPLE_RATE, file.rate)
                if (floats) put(MediaFormat.KEY_PCM_ENCODING, AudioFormat.ENCODING_PCM_FLOAT)
            },
        )
    }

    fun getOutputBuffer(index: Int): ByteBuffer? = buffer.duplicate().apply { clear() }
    fun releaseOutputBuffer(index: Int, render: Boolean) {
        packet = null
        held?.let {
            waits = true
            it.await()
        }
    }
    fun release() {}

    companion object {
        const val BUFFER_FLAG_KEY_FRAME = 1
        const val INFO_OUTPUT_FORMAT_CHANGED = -2
        const val BUFFER_FLAG_END_OF_STREAM = 4
        /** What the next decoder answers with. */
        @Volatile var floats = false
        /** What a decoder waits for after a packet, and whether one waits. */
        @Volatile var held: CountDownLatch? = null
        @Volatile var waits = false
        @Volatile var made = 0
        fun createDecoderByType(type: String) = MediaCodec().also { made++ }
    }
}
