@file:Suppress("NOTHING_TO_INLINE", "UNUSED_PARAMETER")
package exact.android

import android.view.Window
import java.nio.ByteBuffer

internal const val DIALOG_BACKDROPS = false

internal typealias DialogBackdrop = Unit

internal inline fun readDialogBackdrop(buf: ByteBuffer): DialogBackdrop? = null

internal inline fun Window.dim(amount: Float, dialog: Any) = setDimAmount(amount)
