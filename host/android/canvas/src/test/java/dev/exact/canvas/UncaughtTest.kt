package dev.exact.canvas

import org.junit.Assert.assertEquals
import org.junit.Test

class UncaughtTest {
    @Test
    fun messageAddsTheCauseChainAsExpoObserveDoes() {
        val error = IllegalStateException("outer", IllegalArgumentException("middle", RuntimeException("root")))
        assertEquals(
            "java.lang.IllegalStateException: outer\n" +
                "Caused by: java.lang.IllegalArgumentException: middle\n" +
                "Caused by: java.lang.RuntimeException: root",
            Uncaught.message(error),
        )
    }

    @Test
    fun messageStopsAfterFiveCauses() {
        var error: Throwable = RuntimeException("0")
        for (i in 1..8) error = RuntimeException("$i", error)
        assertEquals(6, Uncaught.message(error).lines().size)
    }

    @Test
    fun stackIsOneFramePerLineThenTheCountLeftOut() {
        val error = RuntimeException("deep")
        error.stackTrace = Array(60) { StackTraceElement("dev.exact.App", "f$it", "App.kt", it + 1) }
        val lines = Uncaught.stack(error).lines()
        assertEquals("dev.exact.App.f0(App.kt:1)", lines.first())
        assertEquals(Uncaught.MAX_FRAMES + 1, lines.size)
        assertEquals("… +10 more frames", lines.last())
    }
}
