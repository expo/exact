package exact.modules.exact_media

fun main() {
    val second = 1_000_000_000L
    val gate = MovieSound()
    fun packet(start: Long?, expected: Int) {
        val samples = ShortArray(480) { 42 }
        gate.silence(samples, samples.size, start)
        check(samples.all { it.toInt() == expected }) { "Unexpected sample at $start ns" }
    }

    // Deliver the whole take after unmute, including packets across both boundaries.
    gate.setMuted(true, second)
    gate.setMuted(true, second + 1)
    gate.setMuted(false, 2 * second)
    packet(null, 0)
    packet(second / 2, 42)
    packet(second - 1, 0)
    packet(second + second / 2, 0)
    packet(2 * second - 1, 0)
    packet(2 * second, 42)
    packet(second, 0)

    val quiet = MovieSound()
    quiet.setMuted(true, 0)
    val samples = ShortArray(480) { 42 }
    quiet.silence(samples, samples.size, 0)
    check(samples.all { it.toInt() == 0 })
}
