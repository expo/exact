package exact.modules.exact_clipboard

import android.content.ClipData
import android.content.ClipboardManager
import android.os.PersistableBundle
import android.os.TransactionTooLargeException
import exact.android.ExactModuleContext

/** `ClipDescription.EXTRA_IS_SENSITIVE`, which has this name from Android 13. Earlier versions show no preview. */
private const val IS_SENSITIVE = "android.content.extra.IS_SENSITIVE"

internal suspend fun writeText(context: ExactModuleContext, text: String, sensitive: Boolean?, expiresIn: Double?) =
    write(context, ClipData.newPlainText("exact-clipboard", text), sensitive, expiresIn)

/** Runs on the worker: the system call waits for another process. */
internal fun write(context: ExactModuleContext, clip: ClipData, sensitive: Boolean?, expiresIn: Double?) {
    require(expiresIn == null) { "Android has no expiry to set" }
    if (sensitive == true) {
        clip.description.extras = PersistableBundle().apply { putBoolean(IS_SENSITIVE, true) }
    }
    val app = checkNotNull(context.androidContext) { "The call has ended" }
    check(!context.stopped) { "A write needs the app in the foreground" }
    if (!writeClip(app.getSystemService(ClipboardManager::class.java), clip)) throw TransactionTooLargeException()
}
