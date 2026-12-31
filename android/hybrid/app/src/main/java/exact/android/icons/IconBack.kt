package exact.android

import android.content.Intent
import android.os.Bundle
import android.os.Build
import android.window.OnBackInvokedCallback
import android.window.OnBackInvokedDispatcher
import android.window.SystemOnBackInvokedCallbacks
import exact.android.images.SourcePictureActivity

internal const val ICON_BACK = true

/** The app-icon package's LauncherActivity adds this extra to the intent that it passes on. */
private const val FROM_ICON = "exact.android.fromIcon"

/**
 * Back on the first screen of an app with alternate icons. Android 12 and later keep a task behind
 * when its first activity is a launcher entry. Here the entry is an alias of LauncherActivity, so
 * Android would finish ExactActivity and lose what the app holds in memory.
 */
open class IconActivity : SourcePictureActivity() {
    private var keeps = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // onNewIntent can replace the intent after the task starts.
        keeps = Build.VERSION.SDK_INT >= 31 && isTaskRoot &&
            intent.action == Intent.ACTION_MAIN && intent.getBooleanExtra(FROM_ICON, false) &&
            (intent.hasCategory(Intent.CATEGORY_LAUNCHER) || intent.hasCategory(Intent.CATEGORY_LEANBACK_LAUNCHER))
    }

    // One callback for the activity's life. Android 16 remembers its own only weakly, and answers
    // null to a second request once the first callback has been collected.
    private val leave: OnBackInvokedCallback by lazy {
        // The system's callback also keeps the animation to the home screen.
        if (Build.VERSION.SDK_INT >= 36) SystemOnBackInvokedCallbacks.moveTaskToBackCallback(this)
        else OnBackInvokedCallback { moveTaskToBack(true) }
    }
    private var taken = false

    /** Takes Back while [first] is true: the app is in front and has nothing to go back to. */
    internal fun syncIconBack(first: Boolean) {
        if (!keeps || Build.VERSION.SDK_INT < 33 || first == taken) return
        taken = first
        val dispatcher = onBackInvokedDispatcher
        if (first) dispatcher.registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT, leave)
        else dispatcher.unregisterOnBackInvokedCallback(leave)
    }

    override fun onDestroy() {
        syncIconBack(false)
        super.onDestroy()
    }

    @Deprecated("Back fallback for API < 33")
    @Suppress("DEPRECATION")
    override fun onBackPressed() {
        if (!keeps || !moveTaskToBack(true)) super.onBackPressed()
    }
}
