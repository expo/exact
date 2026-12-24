package exact.android

internal const val VIEWPORT_SCHEME = true

// Only the session owner reads these fields. A later drain retries a refused change.
open class WindowScheme {
    private var applied = false
    private var requested = false
    private var queued: Boolean? = null

    internal fun startScheme(dark: Boolean) {
        applied = dark
        requested = dark
    }

    internal val pending get() = requested != applied

    internal fun requestScheme(dark: Boolean, paletteChanged: Boolean): Boolean {
        requested = dark
        if (paletteChanged) queued = applied
        return paletteChanged || pending
    }

    internal fun commitScheme(accept: (Boolean) -> Boolean) {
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
