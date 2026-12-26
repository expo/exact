package exact.modules.exact_clipboard

import android.content.ClipData
import android.content.ClipboardManager
import android.os.Build

/**
 * What a clip may take of the 1 MB buffer that a process has for all its Binder transactions. A
 * larger one fails inside the system call.
 * https://developer.android.com/reference/android/os/TransactionTooLargeException
 */
private const val MAX_CLIP_BYTES = 1_000_000

/** Android 10 sends UTF-16 to the clipboard service, and later versions UTF-8. */
private fun sentBytes(text: CharSequence?): Int = when {
    text == null -> 0
    Build.VERSION.SDK_INT < Build.VERSION_CODES.R || text.length > MAX_CLIP_BYTES -> text.length * 2
    else -> text.toString().toByteArray().size
}

/** Replaces the clipboard's content, or answers false without a call when the clip is too large. */
internal fun writeClip(manager: ClipboardManager, clip: ClipData): Boolean {
    val item = clip.getItemAt(0)
    if (sentBytes(item.text).toLong() + sentBytes(item.htmlText) > MAX_CLIP_BYTES) return false
    manager.setPrimaryClip(clip)
    return true
}

internal fun writeClipboardText(manager: ClipboardManager, text: String): Boolean =
    writeClip(manager, ClipData.newPlainText("exact-clipboard", text))
