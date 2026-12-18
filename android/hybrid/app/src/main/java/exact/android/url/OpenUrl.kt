package exact.android

import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
import android.provider.Settings
import android.util.Log
import java.net.URI
import java.net.URISyntaxException

internal const val EXACT_OPEN_URL = true

// Even a host without ExactApplication needs an epoch that the UI can read after posting.
internal fun urlApp(plan: ByteArray, shared: Long?): Long {
    val app = shared ?: Native.appCreate(plan)
    check(app != 0L) { "URL delivery requires an Android app session" }
    return app
}

internal object OpenUrlNative {
    @JvmStatic external fun take(handle: Long, epoch: Long): Array<String>?
}

internal fun openUrlScheme(text: String): String? {
    if (text == "app-settings:") return "app-settings"
    val scheme = try {
        URI(text).scheme?.lowercase() ?: return null
    } catch (_: URISyntaxException) {
        return null
    }
    return when (scheme) {
        "http", "https", "mailto", "tel" -> scheme
        "file", "filesystem", "javascript", "vbscript", "data", "blob", "about", "view-source",
        "jar", "intent", "content", "chrome", "app-settings" -> null
        else -> scheme.takeIf { it in openUrlGrants }
    }
}

internal fun ExactActivity.drainOpenUrls(handle: Long, app: Long, active: () -> Boolean) {
    val epoch = Native.appAuthEpoch(app)
    val urls = OpenUrlNative.take(handle, epoch) ?: return
    postOwnerResult {
        if (!active() || isDestroyed || isFinishing) return@postOwnerResult
        for (text in urls) {
            if (epoch != Native.appAuthEpoch(app)) return@postOwnerResult
            val scheme = openUrlScheme(text)
            if (scheme == null) {
                Log.w("Exact", "URL refused. Check open_url.schemes in app.json.")
                continue
            }
            val intent = if (scheme == "app-settings") {
                Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null))
            } else {
                Intent(Intent.ACTION_VIEW, Uri.parse(text).normalizeScheme())
            }
            // URLs and Android exception messages can contain credentials.
            try {
                startActivity(intent)
            } catch (_: ActivityNotFoundException) {
                Log.w("Exact", "No app handles the $scheme URL. Install a handler.")
            } catch (_: SecurityException) {
                Log.w("Exact", "Android refused the $scheme URL. Check handler permissions.")
            }
        }
    }
}
