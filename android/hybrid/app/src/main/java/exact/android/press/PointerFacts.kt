package exact.android

import android.view.KeyEvent
import android.view.MotionEvent

internal fun MotionEvent.pointerLocks(): Int {
    var flags = 0
    if (metaState and KeyEvent.META_CAPS_LOCK_ON != 0) flags = flags or 64
    if (metaState and KeyEvent.META_NUM_LOCK_ON != 0) flags = flags or 128
    if (metaState and KeyEvent.META_SCROLL_LOCK_ON != 0) flags = flags or 256
    return flags
}

/** Only the contact that Android's canvas holds has a previous point. */
internal open class PointerTravel {
    var x = Float.NaN
    var y = Float.NaN
    var width = 1f
    var height = 1f
    var dx = 0f
    var dy = 0f
}

internal fun PointerTravel.track(event: MotionEvent, index: Int, density: Float) {
    val nextX = event.getX(index)
    val nextY = event.getY(index)
    if (x.isFinite()) {
        dx = (nextX - x) / density
        dy = (nextY - y) / density
    }
    x = nextX
    y = nextY
    if (event.pointerType(index) == 16) {
        fun length(px: Float) = (px / density).takeIf { it.isFinite() && it > 0 } ?: 1f
        width = length(event.getTouchMinor(index))
        height = length(event.getTouchMajor(index))
    }
}

internal fun PointerTravel.report(sample: String, cancelled: Boolean): String {
    val mx = if (cancelled) 0f else dx
    val my = if (cancelled) 0f else dy
    if (width == 1f && height == 1f && mx == 0f && my == 0f) return sample
    return "$sample|$width,$height,$mx,$my"
}

internal fun MotionEvent.menuSample(sample: String, density: Float) =
    PointerTravel().apply { track(this@menuSample, 0, density) }.report(sample, false)
