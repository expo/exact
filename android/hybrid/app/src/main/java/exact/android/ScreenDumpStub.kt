@file:Suppress("UNUSED_PARAMETER")
package exact.android

import java.io.PrintWriter

internal typealias PressOwner = OwnerGate

internal inline fun ExactActivity.dumpScreen(writer: PrintWriter, args: Array<String>?) {}
internal inline fun PressOwner.noteRefusal(error: String) {}
