package exact.android

import android.widget.FrameLayout
import java.nio.ByteBuffer

internal const val WEB_FRAMES = false

@Suppress("UNUSED_PARAMETER")
internal class ExactFrameHost(
    root: FrameLayout, scene: SceneState, canvas: ExactCanvasView,
    loaded: (Long, Int, Int, String) -> Unit,
) {
    fun read(buf: ByteBuffer) {}
    fun clear(hard: Boolean) {}
    fun pause(paused: Boolean) {}
    fun sync() {}
}
