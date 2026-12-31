package exact.modules.exact_clipboard

import android.app.Activity
import android.content.ClipboardManager
import android.view.ViewTreeObserver
import exact.android.ExactModuleContext
import kotlin.coroutines.Continuation
import kotlin.coroutines.resume
import kotlin.coroutines.suspendCoroutine

/** Only MIME types cross the module boundary, even when the clip has a label or preview. */
private fun ClipboardManager.kinds(): ClipboardKinds {
    val description = primaryClipDescription
    return ClipboardKinds(
        text = description?.hasMimeType("text/plain") == true,
        url = description?.hasMimeType("text/uri-list") == true,
        html = description?.hasMimeType("text/html") == true,
        image = description?.hasMimeType("image/*") == true,
    )
}

internal suspend fun clipboardKinds(context: ExactModuleContext, emit: suspend (ClipboardKinds) -> Unit): ClipboardKinds {
    val activity = context.androidContext as Activity
    suspendCoroutine { ready -> activity.mainExecutor.execute { ready.resume(Unit) } }
    val board = activity.getSystemService(ClipboardManager::class.java)
    val tree = activity.window.decorView.viewTreeObserver
    var open = true
    var focused = false
    var waiting: Continuation<Unit>? = null
    var latest: ClipboardKinds? = null
    fun wake() {
        val reader = waiting
        waiting = null
        reader?.resume(Unit)
    }
    val listener = ClipboardManager.OnPrimaryClipChangedListener {
        if (open && focused) {
            latest = board.kinds()
            wake()
        }
    }
    val focus = ViewTreeObserver.OnWindowFocusChangeListener { active ->
        if (active != focused) {
            focused = active
            if (active) {
                board.addPrimaryClipChangedListener(listener)
                listener.onPrimaryClipChanged()
            } else {
                board.removePrimaryClipChangedListener(listener)
            }
        }
    }
    tree.addOnWindowFocusChangeListener(focus)
    try {
        context.onStop {
            open = false
            wake()
        }
        if (open) focus.onWindowFocusChanged(activity.hasWindowFocus())
        var sent: ClipboardKinds? = null
        while (open) {
            val next = latest
            if (next == sent) {
                suspendCoroutine { waiting = it }
            } else {
                sent = next
                emit(checkNotNull(next))
            }
        }
    } finally {
        tree.removeOnWindowFocusChangeListener(focus)
        if (focused) board.removePrimaryClipChangedListener(listener)
    }
    return checkNotNull(latest) { "Subscription retired before focus" }
}
