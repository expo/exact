@file:Suppress("NOTHING_TO_INLINE", "UNUSED_PARAMETER")

package exact.android

import java.nio.ByteBuffer

internal inline fun android.text.Spanned.pillPaint(range: IntRange, ink: android.text.TextPaint) = ink
internal const val MARKDOWN_BIT = 0
internal const val MARKDOWN_FIELD = false
internal typealias MarkdownHost = DisclosureHost
internal typealias MarkdownEditText = ExactFieldHost.ExactEditText
internal typealias MarkdownBinding = Any

internal inline fun ByteBuffer.skipFormats(rows: ByteBuffer) {}
internal inline fun ByteBuffer.formatWords(row: Int) = ""
internal inline fun ExactFieldHost?.inOrder(id: Int, command: () -> Unit) = command()
internal inline fun ExactFieldHost.dropCommands() {}
internal inline fun ExactFieldHost.formatField(id: Int, words: String) {}
internal inline fun ExactFieldHost.FieldBinding.batchEnded() {}
internal inline fun ExactFieldHost.syncMarkdown(binding: ExactFieldHost.FieldBinding) {}
internal inline fun MarkdownEditText.resetMarkdownHistory() {}
