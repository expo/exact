package exact.modules.exact_clipboard

import android.content.ClipData
import android.content.ClipboardManager
import exact.android.ExactModuleContext
import kotlin.coroutines.suspendCoroutine

private const val MAX_BYTES = 1 shl 20

/** Text that is already in the clip. Unlike `coerceToText`, this opens no other app's provider. */
private fun textOf(item: ClipData.Item): CharSequence? =
    item.text ?: item.uri?.takeIf { it.scheme !in setOf("content", "file", "android.resource") }?.toString()

internal suspend fun readText(context: ExactModuleContext): ClipboardText {
    val manager = checkNotNull(context.androidContext).getSystemService(ClipboardManager::class.java)
    return suspendCoroutine { reply ->
        Thread { reply.resumeWith(runCatching { ClipboardText(text = read(manager)) }) }.start()
    }
}

private fun read(manager: ClipboardManager): String? {
    val clip = manager.primaryClip ?: return null
    val text = (0 until clip.itemCount).firstNotNullOfOrNull { textOf(clip.getItemAt(it)) } ?: return null
    // A UTF-8 encoding has at least as many bytes as the text has UTF-16 units.
    require(text.length <= MAX_BYTES && text.toString().toByteArray().size <= MAX_BYTES) {
        "The clipboard holds more than 1 MiB of text"
    }
    return text.toString().ifEmpty { null }
}
