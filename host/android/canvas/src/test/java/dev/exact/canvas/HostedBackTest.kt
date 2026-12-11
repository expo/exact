package dev.exact.canvas

import android.content.Intent
import android.os.Handler
import android.os.Looper
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.mutableStateOf
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import org.robolectric.util.ReflectionHelpers
import java.time.Duration
import java.util.concurrent.FutureTask

/**
 * Verifies consecutive hosted `BackHandler` presses through `dispatchHostedBack` + `awaitHostedBackFrame`
 * under Compose's production `WindowRecomposer` (`AndroidUiFrameClock` backed by `Choreographer`), without
 * `createEmptyComposeRule()` replacing the frame clock.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [31], manifest = Config.NONE, shadows = [HeadlessLaunchTest.Host::class, AuthTest.Environment::class])
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class HostedBackTest {
    @Test fun consecutiveAgentBacksWaitForComposeRecompositionBeforeSecondPress() {
        Exact.owner = null; Exact.reader = null; Exact.live = true; Exact.unshown = false
        HeadlessLaunchTest.Host.backTargets = intArrayOf(1, 1, 1)
        AuthTest.Environment.values.clear()
        val controller = Robolectric.buildActivity(
            ComposeModuleTest.Reader::class.java,
            Intent().putExtra("owner", "0").putExtra("asyncboot", "0").putExtra("splashfade", "1").putExtra("warmlaunch", "0"),
        )
        controller.create().start().resume().visible()
        val activity = controller.get()
        val requests = ReflectionHelpers.getField<Requests>(activity, "requests")
        requests.perform(intArrayOf(5, 0, 1, 1))
        activity.mount()

        val level = mutableStateOf(1)
        activity.module.view.setContent {
            BackHandler(enabled = level.value > 0) { level.value-- }
            BasicText("level ${level.value}")
        }
        // Let the initial composition mount and register its BackHandler.
        val mainLooper = Shadows.shadowOf(Looper.getMainLooper())
        repeat(3) {
            mainLooper.idle()
            mainLooper.idleFor(Duration.ofMillis(16))
        }

        val mainHandler = Handler(Looper.getMainLooper())
        val runOnMain: (() -> Boolean) -> Boolean = { work ->
            val task = FutureTask(work)
            mainHandler.post(task)
            task.get()
        }
        val outcomes = arrayOfNulls<HostedBackResult>(2)
        val worker = Thread {
            outcomes[0] = dispatchHostedBack(runOnMain) { awaitHostedBackFrame(1_000L) }
            outcomes[1] = dispatchHostedBack(runOnMain) { awaitHostedBackFrame(1_000L) }
        }
        worker.start()
        val deadline = System.nanoTime() + 5_000_000_000L
        while (worker.isAlive && System.nanoTime() < deadline) {
            mainLooper.idle()
            mainLooper.idleFor(Duration.ofMillis(16))
            Thread.sleep(5)
        }
        worker.join(1_000L)
        assertFalse("worker timed out", worker.isAlive)
        assertEquals(HostedBackResult(HostedBackKind.Handled), outcomes[0])
        assertEquals(HostedBackResult(HostedBackKind.PassThrough), outcomes[1])
        assertEquals(0, level.value)

        controller.pause().stop().destroy()
    }
}
