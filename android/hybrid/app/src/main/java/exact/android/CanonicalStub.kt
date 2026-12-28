@file:Suppress("UNUSED_PARAMETER")
package exact.android

import android.graphics.Canvas

// CANONICAL guards each call.
internal const val CANONICAL = false
internal typealias CanonicalPage = Unit

internal fun canonicalPage() {}
internal fun CanonicalPage.join(session: Long) {}
internal fun CanonicalPage.close() {}
internal fun CanonicalPage.draw(view: ExactCanvasView, canvas: Canvas, ground: Int) = false
internal fun CanonicalPage.body(view: ExactCanvasView, canvas: Canvas, node: SceneNode) = false
