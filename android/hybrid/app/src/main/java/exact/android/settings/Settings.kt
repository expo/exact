package exact.android

import android.content.Context
import android.content.SharedPreferences
import java.util.concurrent.CompletableFuture

internal const val ROOT_SETTINGS = true

internal fun createApp(plan: ByteArray, preferences: SharedPreferences): Long =
    SettingsNative(preferences).createApp(plan)

/** Writes every setting saved so far to disk. Call it off the UI and owner threads. */
internal fun Context.flushSettings() {
    // A commit without changes also writes what `apply` left waiting.
    getSharedPreferences("exact.state", Context.MODE_PRIVATE).edit().commit()
}

/**
 * Holds back a write to a server until the settings are on disk. Otherwise an app that Android ends
 * in between could forget what it did with a request that the server has. The future ends
 * cancelled, which makes the coordinator send. Null sends at once.
 */
internal fun ExactActivity.settingsSaved(): CompletableFuture<HttpReply>? =
    CompletableFuture<HttpReply>().takeIf { saved ->
        keptStore.execute {
            flushSettings()
            saved.cancel(false)
        }
    }

internal class SettingsNative(private val preferences: SharedPreferences) {
    external fun createApp(plan: ByteArray): Long

    // A null argument reads. A persisted optional value is the JSON string "null". No state takes
    // an empty text, so a saved value that is too long or not a text reads as one.
    fun setting(key: String, value: String?, limit: Int): String? {
        if (value != null) {
            // Publish to other windows now and schedule the disk write on Android's writer.
            // Empty text requests removal. JSON encodes an empty string as two quotes.
            preferences.edit().putString(key, value.ifEmpty { null }).apply()
            return null
        }
        return try {
            preferences.getString(key, null)?.let { if (it.length <= limit) it else "" }
        } catch (_: ClassCastException) {
            ""
        }
    }
}
