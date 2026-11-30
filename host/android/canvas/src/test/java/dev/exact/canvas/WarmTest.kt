package dev.exact.canvas

import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.lang.reflect.Field

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [31], manifest = Config.NONE)
class WarmTest {
    private fun worker(warm: Warm): Any? {
        val f: Field = Warm::class.java.getDeclaredField("worker")
        f.isAccessible = true
        return f.get(warm)
    }

    @Test fun pokeSkipsWhileFramesAreActivelyDrawing() {
        val warm = Warm()
        try {
            warm.drew()
            warm.poke()
            assertNull("an active frame keeps the GPU warm without spawning a warm worker", worker(warm))
        } finally {
            warm.destroy()
        }
    }

    @Test fun pokeDispatchesOffTheMainThreadWhenIdle() {
        val warm = Warm()
        try {
            warm.poke()
            assertNotNull("idle poke creates the off-main warm worker", worker(warm))
        } finally {
            warm.destroy()
        }
    }
}
