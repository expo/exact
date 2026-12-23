@file:Suppress("UNUSED_PARAMETER")
package exact.android

import android.view.MotionEvent
import android.view.View

internal const val PRESS_DETAIL = false
internal const val ACTIVATE = 0

internal fun pointerPress(kind: Int, payload: String) = false
internal fun View.observeTouch(event: MotionEvent) {}
internal fun View.releaseCount(event: MotionEvent, id: Int, gen: Int) = 0
