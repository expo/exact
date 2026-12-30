// JDK-only primitive-argument direct-call variant for benchmarking JNI floor cost (item 4).
// Kept out of the Android DEX because `sun.misc.Unsafe` is not part of the Android SDK API.
package exact.notes

import sun.misc.Unsafe

object NotesUnsafeBest {
    private val unsafe: Unsafe = run {
        val field = Unsafe::class.java.getDeclaredField("theUnsafe")
        field.isAccessible = true
        field.get(null) as Unsafe
    }

    @JvmStatic
    fun bestPrimitive(addr: Long, length: Int, outAddr: Long): Int {
        if (addr == 0L || outAddr == 0L || length < 44) return 1
        val u = unsafe
        val count = u.getInt(addr + 24L)
        val stride = u.getInt(addr + 28L)
        val rowsOffset = u.getInt(addr + 40L)
        var total = 0.0
        var active = 0
        var bestRow = 0
        if (count > 0) {
            if (stride < 20 || rowsOffset < 0) return 1
            val lastEnd = rowsOffset.toLong() + (count - 1).toLong() * stride.toLong() + 20L
            if (lastEnd > length.toLong()) return 1
            var most = Double.NEGATIVE_INFINITY
            var ptr = addr + rowsOffset.toLong()
            val strideL = stride.toLong()
            for (row in 0 until count) {
                if (u.getInt(ptr + 16L) != 0) {
                    val value = u.getDouble(ptr) * u.getDouble(ptr + 8L)
                    total += value
                    active++
                    if (value > most) {
                        most = value
                        bestRow = row
                    }
                }
                ptr += strideL
            }
        }
        u.putDouble(outAddr, total)
        u.putInt(outAddr + 8L, active)
        u.putInt(outAddr + 12L, bestRow)
        return 0
    }
}
