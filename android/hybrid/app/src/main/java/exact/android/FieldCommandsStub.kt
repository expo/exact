@file:Suppress("UNUSED_PARAMETER")
package exact.android

import java.nio.ByteBuffer

internal const val FIELD_COMMANDS = false

internal fun ByteBuffer.blursSurface(surface: Int, top: Int): Boolean = false

internal fun ByteBuffer.applyFieldCommands(reveal: (ByteBuffer, Boolean) -> Unit, focus: (Int) -> Unit) {}
