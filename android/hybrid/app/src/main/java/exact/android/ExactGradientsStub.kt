@file:Suppress("NOTHING_TO_INLINE")

package exact.android

import android.graphics.Canvas
import android.graphics.Path
import android.graphics.RectF
import java.nio.ByteBuffer

internal const val EXACT_GRADIENTS_ENABLED: Boolean = false

/**
 * Zero-cost `Table::LinearGradient` (`EXGR`) stub compiled into Android APKs with no
 * `background-image` gradient bindings (`P9`). Replaced by `gradients/ExactGradients.kt`
 * when `--has-gradients` is `1`.
 */
internal class ExactGradients {
    inline fun clear() {}
    inline fun removeNode(@Suppress("UNUSED_PARAMETER") id: Int) {}
    inline fun applyTail(
        @Suppress("UNUSED_PARAMETER") buf: ByteBuffer,
        @Suppress("UNUSED_PARAMETER") scene: SceneState,
    ): Boolean = false
    inline fun hasGradient(@Suppress("UNUSED_PARAMETER") id: Int): Boolean = false
    inline fun isOpaque(@Suppress("UNUSED_PARAMETER") id: Int): Boolean = false
    inline fun isPainted(@Suppress("UNUSED_PARAMETER") id: Int): Boolean = false
    inline fun draw(
        @Suppress("UNUSED_PARAMETER") canvas: Canvas,
        @Suppress("UNUSED_PARAMETER") node: SceneNode,
        @Suppress("UNUSED_PARAMETER") wPx: Float,
        @Suppress("UNUSED_PARAMETER") hPx: Float,
        @Suppress("UNUSED_PARAMETER") density: Float,
        @Suppress("UNUSED_PARAMETER") hasRadius: Boolean,
        @Suppress("UNUSED_PARAMETER") tmpRectF: RectF,
        @Suppress("UNUSED_PARAMETER") tmpPath: Path,
        @Suppress("UNUSED_PARAMETER") tmpRadii: FloatArray,
    ) {}
}
