package exact.modules.exact_clipboard

import android.content.ClipData
import exact.android.ExactModuleContext

internal suspend fun writeHtml(
    context: ExactModuleContext,
    html: String,
    text: String?,
    sensitive: Boolean?,
    expiresIn: Double?,
): String {
    val clean = ExactClipboardSanitizer.sanitizeHtml(html.toByteArray())
    val plain = text ?: ExactClipboardSanitizer.plainText(clean).decodeToString()
    val markup = clean.decodeToString()
    write(context, ClipData.newHtmlText("exact-clipboard-html", plain, markup), sensitive, expiresIn)
    return markup
}
