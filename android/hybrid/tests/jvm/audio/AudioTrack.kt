package android.media

import android.os.Handler

class AudioAttributes {
    companion object {
        const val USAGE_MEDIA = 1
        const val CONTENT_TYPE_MUSIC = 2
    }
    class Builder {
        fun setUsage(usage: Int) = apply { check(usage == USAGE_MEDIA) }
        fun setContentType(type: Int) = apply { check(type == CONTENT_TYPE_MUSIC) }
        fun build() = AudioAttributes()
    }
}

class AudioFormat {
    companion object {
        const val CHANNEL_OUT_MONO = 4
        const val ENCODING_PCM_FLOAT = 4
    }
    class Builder {
        fun setSampleRate(rate: Int) = apply { check(rate == 48000) }
        fun setChannelMask(mask: Int) = apply { check(mask == CHANNEL_OUT_MONO) }
        fun setEncoding(format: Int) = apply { check(format == ENCODING_PCM_FLOAT) }
        fun build() = AudioFormat()
    }
}

class AudioTimestamp {
    @JvmField var framePosition = 0L
    @JvmField var nanoTime = 0L
}

class AudioTrack(private val capacity: Int) {
    companion object {
        const val MODE_STATIC = 0
        const val WRITE_BLOCKING = 0
        const val SUCCESS = 0
        lateinit var latest: AudioTrack
        var onWrite: () -> Unit = {}
        var failPlay = false
    }
    class Builder {
        private var attributes: AudioAttributes? = null
        fun setAudioAttributes(value: AudioAttributes) = apply { attributes = value }
        fun setAudioFormat(format: AudioFormat) = this
        fun setTransferMode(mode: Int) = apply { check(mode == MODE_STATIC) }
        private var capacity = 0
        fun setBufferSizeInBytes(bytes: Int) = apply { capacity = bytes }
        fun build() = AudioTrack(capacity).also {
            checkNotNull(attributes) { "Expected media playback attributes" }
            latest = it
        }
    }
    interface OnPlaybackPositionUpdateListener {
        fun onMarkerReached(track: AudioTrack)
        fun onPeriodicNotification(track: AudioTrack)
    }

    lateinit var listener: OnPlaybackPositionUpdateListener
    var playbackHeadPosition = 0
    var playing = false
    var released = false
    /** The device clock in nanoseconds, and the frame at the output then. */
    var output: Pair<Long, Long>? = null
    fun getTimestamp(stamp: AudioTimestamp): Boolean {
        check(!released)
        val (time, frame) = output ?: return false
        stamp.nanoTime = time
        stamp.framePosition = frame
        return true
    }
    fun setPlaybackPositionUpdateListener(value: OnPlaybackPositionUpdateListener, handler: Handler) {
        listener = value
    }
    fun setNotificationMarkerPosition(frames: Int) = if (frames == 4800) SUCCESS else -1
    lateinit var frames: FloatArray
        private set
    private var loopStart = 0
    private var loopEnd = 0
    fun setLoopPoints(start: Int, end: Int, count: Int): Int {
        check(!playing && count == -1 && start in 0 until end && end <= frames.size)
        loopStart = start
        loopEnd = end
        return SUCCESS
    }
    fun frame(i: Int) = frames[if (i < loopEnd) i else loopStart + (i - loopEnd) % (loopEnd - loopStart)]
    fun write(data: FloatArray, offset: Int, size: Int, mode: Int): Int {
        check(offset == 0 && size == data.size && size * 4 == capacity && mode == WRITE_BLOCKING)
        frames = data
        val action = onWrite
        onWrite = {}
        action()
        return size
    }
    fun play() {
        check(!failPlay && !released)
        playing = true
    }
    fun release() {
        check(!released)
        released = true
    }
}
