// Java runtime (JVM & Android ART) helpers and direct function `best` for Notes.
package exact.notes

import exact.app.Kept
import exact.app.thread
import exact.app.waker
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.atomic.AtomicBoolean

internal class NotesPlatformState {
    val closing = AtomicBoolean(false)
    val reading = AtomicBoolean(false)

    fun markClosing() {
        closing.set(true)
    }

    fun isReading(): Boolean = reading.get()
}

/** Reads `table` on a tracked background thread `rounds` times, or until closing for 0. */
internal suspend fun runSum(state: NotesPlatformState, rounds: Int, table: Kept): Double {
    val wake = waker()
    return thread {
        table.use { kept ->
            var round = 0
            while (true) {
                val total = kept.read { bestOf(it).total }
                state.reading.set(true)
                round++
                if (round == rounds || state.closing.get()) {
                    return@use total
                }
                wake.wake()
            }
            @Suppress("UNREACHABLE_CODE")
            0.0
        }
    }
}

/**
 * Direct-function entry points called from `exact_kotlin_jni.c` using only standard Java APIs
 * (compatible with both JDK 21 and Android API 37).
 */
object NotesBest {
    private fun scanBuffer(buf: ByteBuffer, len: Int, out: ByteBuffer): Int {
        if (len < 44) return 1
        buf.order(ByteOrder.LITTLE_ENDIAN)
        val count = buf.getInt(24)
        val stride = buf.getInt(28)
        val rowsOffset = buf.getInt(40)
        var total = 0.0
        var active = 0
        var bestRow = 0
        if (count > 0) {
            if (stride < 20 || rowsOffset < 0) return 1
            val lastEnd = rowsOffset.toLong() + (count - 1).toLong() * stride.toLong() + 20L
            if (lastEnd > len.toLong()) return 1
            var most = Double.NEGATIVE_INFINITY
            var at = rowsOffset
            for (row in 0 until count) {
                if (buf.getInt(at + 16) != 0) {
                    val value = buf.getDouble(at) * buf.getDouble(at + 8)
                    total += value
                    active++
                    if (value > most) {
                        most = value
                        bestRow = row
                    }
                }
                at += stride
            }
        }
        out.order(ByteOrder.LITTLE_ENDIAN)
        out.putDouble(0, total)
        out.putInt(8, active)
        out.putInt(12, bestRow)
        return 0
    }

    @JvmStatic
    fun bestDirect(table: ByteBuffer?, out: ByteBuffer): Int {
        if (table == null) return 1
        return scanBuffer(table, table.capacity(), out)
    }

    @JvmStatic
    fun bestReused(table: ByteBuffer, length: Int, out: ByteBuffer): Int =
        scanBuffer(table, length, out)

    @JvmStatic
    fun bestNoop(a: Long, b: Int): Double = (a and 1L).toDouble() + b.toDouble()

    @JvmStatic
    fun bestInJvm(table: ByteBuffer, calls: Int): Double {
        table.order(ByteOrder.LITTLE_ENDIAN)
        val out = ByteBuffer.allocateDirect(16).order(ByteOrder.LITTLE_ENDIAN)
        val len = table.capacity()
        var acc = 0.0
        for (i in 0 until calls) {
            scanBuffer(table, len, out)
            acc += out.getDouble(0)
        }
        return acc
    }
}
