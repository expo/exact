package exact.android

internal object VideoCutsTest {
    @JvmStatic fun main(args: Array<String>) {
        val ends = mutableListOf<Int>()
        val clock = CutClock(cuts("0:2,5:6,9:10")) { ends.add(it) }
        check(listOf(0, 1999, 2000, 2999, 3000, 4000).map(clock::source) ==
            listOf(0, 1999, 5000, 5999, 9000, 10000))
        check(clock.advance(1999) == 1L && ends.isEmpty())
        check(clock.advance(3100) == null && ends == listOf(2000, 6000))
        ends.clear()
        check(clock.seek(3500) == 2000L)
        check(clock.source(1999) == 5000)
        check(clock.advance(2000) == 1000L && ends.isEmpty())
        val edit = CutClock(cuts("1:2,5:7")) { error("seek crossed a boundary") }
        check(edit.seek(clock.source(2500).toLong()) == 1500L)
        check(edit.source(1500) == 5500)
        check(edit.advance(1500) == null)
        check(clock.seek(12000) == 4000L)
        check(clock.advance(4000) == null && ends.isEmpty())
        for (bad in listOf("", "1", "1:1", "1:2,1:3", "1:Infinity", "-1:0", " 0 : 2 , 5 : 6 ", "1f:2")) {
            check(runCatching { cuts(bad) }.isFailure) { "accepted <$bad>" }
        }
    }
}
