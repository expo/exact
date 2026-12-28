package exact.android

import java.nio.ByteBuffer
import java.nio.ByteOrder
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [29, 36], manifest = Config.NONE)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class SpacedLettersTest {
    /** The letters that have an advance of their own. A ligature gives its first letter all of it. */
    private fun shaped(text: String, spaced: Boolean, rtl: Boolean = false): Int {
        val run = ByteBuffer.wrap(Tier2Shaper().shapeRun(text, 0, text.length, "sans-serif", 16f, 400, rtl, "", spaced))
            .order(ByteOrder.LITTLE_ENDIAN)
        run.float
        repeat(run.int) { run.get(ByteArray(run.short.toInt())) }
        return (0 until run.int).count {
            val advance = run.getFloat(run.position() + 6)
            run.position(run.position() + 22)
            advance > 0f
        }
    }

    private fun painted(text: String, spacing: Float): Int {
        val paint = TextMeasurer(1f).paintFor(16f, 400, 0, false, false, spacing)
        val advances = FloatArray(text.length)
        paint.getTextRunAdvances(text.toCharArray(), 0, text.length, 0, text.length, false, advances, 0)
        return advances.count { it > 0f }
    }

    @Test
    fun spacedLettersFormNoOptionalLigature() {
        assertEquals(4, shaped("office", spaced = false))
        assertEquals(6, shaped("office", spaced = true))
        assertEquals(4, painted("office", 0f))
        // Android itself keeps the ligature at this spacing.
        assertEquals(6, painted("office", 0.25f))
        assertEquals(6, painted("office", 3f))
        for (spaced in listOf(false, true)) assertEquals(3, shaped("سلام", spaced, rtl = true))
    }
}
