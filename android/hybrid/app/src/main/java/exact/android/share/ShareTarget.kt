package exact.modules.exact_share

import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Bundle
import android.widget.Toast
import java.net.URLEncoder

private const val LIMIT = 65_536
private const val TITLE_LIMIT = 4_096

/** A web address without a user name or password. */
private val LINK = Regex("""https?://[^\s/?#@\\]+([/?#]\S*)?""", RegexOption.IGNORE_CASE)

/**
 * The route for a share, or null when the share holds nothing that the app asked for. [target] is
 * the action and `name=part` for each query parameter, separated by `;`.
 */
internal fun shareRoute(target: String, title: String, text: String): String? {
    val names = target.substringAfter('?').split(';').associate { it.substringAfter('=') to it.substringBefore('=') }
    val shared = text.trim()
    // Android has no field for a link, so senders put it in the text.
    val link = when {
        "url" !in names -> ""
        LINK.matches(shared) -> shared
        // The app gets the whole text and can look for the link itself.
        "text" in names -> ""
        else -> shared.split(Regex("""\s+""")).filter(LINK::matches).singleOrNull().orEmpty()
    }
    var end = minOf(title.length, TITLE_LIMIT)
    if (end < title.length && title[end - 1].isHighSurrogate()) end--
    val values = mapOf("url" to link, "title" to title.take(end), "text" to if (link.isEmpty()) text else "")
    val parts = values.filter { (part, value) -> part in names && value.isNotEmpty() }
    // A title names a link or a text. It is a share of its own only for an app that takes no other.
    if (parts.keys.all { it == "title" } && (parts.isEmpty() || names.size > 1)) return null
    if (parts.values.sumOf { it.toByteArray().size } > LIMIT) return null
    val query = parts.map { (part, value) -> "${names[part]}=${URLEncoder.encode(value, "UTF-8").replace("+", "%20")}" }
    return "${target.substringBefore('?')}?${query.joinToString("&")}"
}

/**
 * The app's entry in the share sheet. The sheet starts it in a task of its own, and it opens the
 * route in the app's one window and ends.
 */
class ShareTarget : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val info = packageManager.getActivityInfo(componentName, PackageManager.GET_META_DATA)
        val title = intent.getCharSequenceExtra(Intent.EXTRA_SUBJECT) ?: intent.getCharSequenceExtra(Intent.EXTRA_TITLE)
        val text = intent.getCharSequenceExtra(Intent.EXTRA_TEXT)
        val route = shareRoute(info.metaData.getString("exact.share")!!, title?.toString().orEmpty(), text?.toString().orEmpty())
        if (route == null) {
            Toast.makeText(this, "Nothing was shared. Share a web link, or up to 64 KB of text.", Toast.LENGTH_LONG).show()
        } else {
            // Android starts a closed app from Recents with the first intent of its task. That is
            // the launcher's, so the share does not open again.
            val launch = window(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER)
            startActivities(arrayOf(launch, window(Intent.ACTION_VIEW).setData(Uri.parse("https://localhost$route"))))
        }
        finishAndRemoveTask()
    }

    private fun window(action: String) = Intent(action).setClassName(this, "exact.android.ExactActivity")
        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
}
