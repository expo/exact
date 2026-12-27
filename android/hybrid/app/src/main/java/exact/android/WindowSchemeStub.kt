@file:Suppress("UNUSED_PARAMETER")
package exact.android

internal const val VIEWPORT_SCHEME = false
typealias WindowScheme = QueuedScheme

/** The scheme in an app that does not read it. Only the owner uses this. */
open class QueuedScheme {
    /** The session has it, and no scene has brought it yet. */
    private var queued: Boolean? = null

    internal fun requestScheme(dark: Boolean): Boolean {
        queued = dark
        return true
    }

    internal fun takeScheme(ready: Boolean): Boolean? {
        if (!ready) return null
        return queued.also { queued = null }
    }
}

internal fun ExactThemeState.startScheme(dark: Boolean) {}
internal inline fun ExactThemeState.sampleScheme(dark: Boolean, paletteChanged: Boolean, post: (Boolean) -> Unit) = post(dark)
internal fun ExactThemeState.setDark(handle: Long, dark: Boolean, nowMs: Long) = false
internal inline fun <T> ExactThemeState.drainScheme(accept: (Boolean) -> Boolean, take: () -> T): T = take()
