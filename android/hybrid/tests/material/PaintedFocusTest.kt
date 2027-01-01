package exact.android

import org.junit.BeforeClass
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The controls that ship, with the engine ranking the previous row through JNI. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36], manifest = Config.NONE, qualifiers = "mdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class PaintedFocusTest : FocusStopCases() {
    companion object {
        @BeforeClass @JvmStatic fun loadEngine() {
            check(!NATIVE_CONTROLS)
            System.load(requireNotNull(System.getenv("EXACT_ANDROID_JNI")))
        }
    }
}

// Only a Material button waits for window focus events before dispatching a press.
internal val SceneState.focus: FocusQueue get() = error("Painted buttons dispatch synchronously")
