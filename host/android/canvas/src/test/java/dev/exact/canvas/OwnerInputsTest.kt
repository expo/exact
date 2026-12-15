package dev.exact.canvas

import android.os.Handler
import android.os.HandlerThread
import android.os.Looper
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.LooperMode

/** The exact thread's input queue ([OwnerInputs]), on a looper the test turns by hand. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [31], manifest = Config.NONE)
@LooperMode(LooperMode.Mode.PAUSED)
class OwnerInputsTest {
    private val handler = Handler(Looper.getMainLooper())
    private val inputs = OwnerInputs(handler)
    private val ran = ArrayList<String>()
    private fun idle() = shadowOf(Looper.getMainLooper()).idle()

    /** Input runs before what was queued ahead of it (a turn's frame, a reply), and in the order it came: a
     * field's edit before the key that follows it. */
    @Test fun inputRunsInItsOrderAheadOfWhatWasQueuedBeforeIt() {
        handler.post { ran += "turn" }
        inputs.post { ran += "edit" }
        inputs.post { ran += "key" }
        handler.post { ran += "reply" }
        inputs.post { ran += "tap" }
        idle()
        assertEquals(listOf("edit", "key", "tap", "turn", "reply"), ran)
    }

    /** Ordered work (a window change, a boot) runs where a plain post would, and the input after it waits for it:
     * a scroll sent after a window change is taken in that window. */
    @Test fun orderedWorkKeepsItsPlaceAndHoldsTheInputAfterIt() {
        handler.post { ran += "turn" }
        inputs.post { ran += "scroll before" }
        inputs.postOrdered { ran += "window ${inputs.running}" }
        inputs.post { ran += "scroll after" }
        handler.post { ran += "reply" }
        inputs.run()
        assertEquals(listOf("scroll before"), ran)
        idle()
        assertEquals(listOf("scroll before", "turn", "window false", "scroll after", "reply"), ran)
    }

    /** A scroll step waits where a plain post would run it, so it takes the moves sent meanwhile; a turn that comes
     * first takes it before its frame, and input sent after it takes it along, in order. */
    @Test fun aScrollStepWaitsForItsPlaceOrTheNextTurn() {
        handler.post { ran += "reply" }
        inputs.postStep { ran += "step 1" }
        idle()
        inputs.postStep { ran += "step 2" }
        inputs.run(); ran += "frame"
        handler.post { ran += "turn" }
        inputs.postStep { ran += "step 3" }
        inputs.post { ran += "up" }
        idle()
        assertEquals(listOf("reply", "step 1", "step 2", "frame", "step 3", "up", "turn"), ran)
    }

    /** A turn takes the input queued before its frame; the runs asked for meanwhile then find none. */
    @Test fun aTurnTakesTheInputQueuedBeforeItsFrame() {
        inputs.post { ran += "down" }
        inputs.post { ran += "move" }
        inputs.run()
        ran += "frame"
        idle()
        assertEquals(listOf("down", "move", "frame"), ran)
    }

    /** Input queued by input runs after it in the same run, which is running only while it does. */
    @Test fun inputQueuedWhileInputRunsFollowsIt() {
        inputs.post {
            ran += "first ${inputs.running}"
            inputs.post { ran += "third" }
            inputs.run()
            ran += "second"
        }
        assertFalse(inputs.running)
        idle()
        assertEquals(listOf("first true", "second", "third"), ran)
        assertFalse(inputs.running)
    }

    /** Input that throws leaves what came after it to the next run. */
    @Test fun inputAfterOneThatThrowsStillRuns() {
        inputs.post { throw IllegalStateException("refused") }
        inputs.post { ran += "next" }
        assertThrows(IllegalStateException::class.java) { inputs.run() }
        assertFalse(inputs.running)
        inputs.run()
        assertEquals(listOf("next"), ran)
    }

    /** A thread that has ended takes no input, and says so: a wait for it must not wait for nothing. */
    @Test fun aThreadThatEndedRefusesInput() {
        val thread = HandlerThread("ended").apply { start() }
        val ended = OwnerInputs(Handler(thread.looper))
        thread.quit()
        thread.join()
        assertFalse(ended.post { ran += "never" })
        assertFalse(ended.postOrdered { ran += "never" })
        ended.run()
        assertEquals(emptyList<String>(), ran)
    }
}
