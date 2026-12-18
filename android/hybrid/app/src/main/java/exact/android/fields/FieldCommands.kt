package exact.android

import java.nio.ByteBuffer

internal const val FIELD_COMMANDS = true

internal fun ByteBuffer.blursSurface(surface: Int, top: Int): Boolean =
    surface == top && (position() + 4 until limit() step 24).any { getInt(it) == 4 }

// Pass each run of reveals, including its insets, to the canvas in authored order.
internal inline fun ByteBuffer.applyFieldCommands(reveal: (ByteBuffer, Boolean) -> Unit, focus: (Int) -> Unit) {
    val end = limit()
    var start = position()
    // Only the last reveal may start a glide, even with field commands in between.
    var last = end - 24
    while (last >= start && getInt(last + 4) >= 3) last -= 24
    while (start < end) {
        if (getInt(start + 4) >= 3) {
            focus(getInt(start))
            start += 24
        } else {
            position(start)
            do {
                start += 24
            } while (start < end && getInt(start + 4) < 3)
            limit(start)
            reveal(this, start > last)
            limit(end)
        }
    }
    position(end)
}
