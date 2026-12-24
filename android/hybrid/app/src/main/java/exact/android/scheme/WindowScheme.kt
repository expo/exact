package exact.android

internal const val VIEWPORT_SCHEME = true

open class WindowScheme {
    external fun setDark(handle: Long, dark: Boolean, nowMs: Long): Boolean

    // The UI compares system samples. The displayed scene can still be one frame behind.
    private var observed = false

    internal fun observeScheme(dark: Boolean): Boolean {
        if (observed == dark) return false
        observed = dark
        return true
    }

    // After boot only the owner reads or changes these fields.
    private var applied = false
    private var requested = false
    private var queued: Boolean? = null

    internal fun startScheme(dark: Boolean) {
        observed = dark
        applied = dark
        requested = dark
    }

    internal val pending get() = requested != applied

    internal fun requestScheme(dark: Boolean, paletteChanged: Boolean): Boolean {
        requested = dark
        if (paletteChanged) queued = applied
        return paletteChanged || pending
    }

    internal fun commitScheme(handle: Long, nowMs: Long) {
        commitScheme { setDark(handle, it, nowMs) }
    }

    internal inline fun commitScheme(accept: (Boolean) -> Boolean) {
        if (pending && accept(requested)) {
            applied = requested
            queued = applied
        }
    }

    // A whole scene follows any older flight and its command-only updates.
    internal fun takeScheme(ready: Boolean): Boolean? {
        if (!ready) return null
        return queued.also { queued = null }
    }
}
