package exact.android

import android.os.Handler
import android.os.Looper
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.roundToInt

internal const val VIDEO_PART = true

/** `MediaPlayer` has no end to set, and hands its pictures over two frames before they show. */
private const val LEAD_MS = 42

/** Milliseconds of a file, without the last one. */
internal data class Span(val start: Int, val end: Int) {
    fun meets(next: Span) = abs(next.start - end) <= 1
}

private val WHOLE = Span(0, Int.MAX_VALUE)

internal fun videoPart(look: () -> Unit) = VideoPart(look)

/**
 * The part of its file that a video plays from `startTime` to `endTime`, and the part that follows it.
 * It stays while the video is off screen and has no player. `look` runs when the end can be near.
 */
internal class VideoPart(private val look: () -> Unit) : Runnable {
    private val main = Handler(Looper.getMainLooper())
    private var file: Any? = null
    private var span: Span? = null
    private var next: Span? = null
    /** What the app set last. */
    private var asked = WHOLE

    val start get() = (span ?: WHOLE).start
    /** The app set another part than the one that plays last. */
    val changed get() = asked != (next ?: span)

    /** Takes the times off the end of `raw`, where the engine puts their bits. Times that select nothing change nothing. */
    fun take(raw: String?): String {
        if (raw == null) {
            asked = WHOLE
            return ""
        }
        val fields = raw.split('\u0000')
        val (from, to) = fields.takeLast(2).map { bits ->
            if (bits.isEmpty()) null else Double.fromBits(java.lang.Long.parseUnsignedLong(bits, 16))
        }
        val start = from ?: 0.0
        if (start >= 0 && (to == null || to > start)) {
            val first = (start * 1000).roundToInt()
            asked = Span(first, to?.let { (it * 1000).roundToInt().coerceAtLeast(first + 1) } ?: Int.MAX_VALUE)
        }
        return fields.dropLast(2).joinToString("\u0000")
    }

    /** A player of [of] is ready. Another file starts with the part that the app set. */
    fun enter(of: Any) {
        if (file == of) return
        file = of
        span = asked
        next = null
    }

    /** True for the first times of a video that played [of] without any. It plays the whole file until then. */
    fun joins(of: Any): Boolean {
        if (span != null) return false
        file = of
        span = WHOLE
        return true
    }

    /** Whether the part that the app set starts now. While the video [plays], it waits for the end of this one. */
    fun turns(plays: Boolean): Boolean {
        next = null
        if (asked == span) return false
        if (plays) next = asked else span = asked
        return !plays
    }

    /** Goes to the part that follows, if there is one, and answers whether it starts where this one ends. */
    fun advance(): Boolean? {
        val to = next ?: return null
        val joined = span!!.meets(to)
        span = to
        next = null
        return joined
    }

    /** The end in a file of this [length], or 0 when neither is known. */
    fun end(length: Int): Int {
        val end = (span ?: WHOLE).end
        return if (length > 0) minOf(end, length) else if (end == Int.MAX_VALUE) 0 else end
    }

    /** Where a move to [ms] ends. A move into the part that follows starts that part. */
    fun within(ms: Int, length: Int): Int {
        next?.let { if (ms >= it.start && ms < it.end) advance() }
        val end = end(length)
        return maxOf(start, if (end > 0) minOf(ms, end - 1) else ms)
    }

    /** The time until the player that is [at] has to leave this part. Null leaves that to the end of the file. */
    fun left(at: Int, length: Int, rate: Float): Long? {
        val end = end(length)
        val joined = next?.let { span!!.meets(it) } == true
        if (end == 0 || end == length && !joined) return null
        val lead = if (joined) 0f else minOf(LEAD_MS * rate, (end - start) / 2f)
        return ceil((end - lead - at) / rate).toLong()
    }

    fun rest() = main.removeCallbacks(this)

    fun lookIn(ms: Long) {
        // A player that waits for data keeps its time.
        main.postDelayed(this, ms.coerceAtLeast(4))
    }

    override fun run() = look()
}
