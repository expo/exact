@file:Suppress("UNUSED_PARAMETER", "NOTHING_TO_INLINE")

package exact.android

import android.view.View

typealias KeyboardOwner = PlacementOwner
internal inline val SceneState.keyboardMotion get() = KeyboardMotionStub

internal object KeyboardMotionStub {
    inline fun attach(root: View, onFrame: () -> Unit) {}
    inline fun pad(window: WindowSample, bottom: Float, pad: (WindowSample) -> Unit) = pad(window.copy(bottom = bottom))
    inline fun hold(window: WindowSample) {}
    inline fun release() {}
    inline fun <T> settled(block: () -> T): T = block()
    inline fun shownScrollY(node: SceneNode, y: Float) = y
    inline fun imageHeight(node: SceneNode): Float? = null
}
