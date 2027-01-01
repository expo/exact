// Thread-safe resource refresh invalidation (LLP 1279 step 5c).
// Shared unchanged between JVM/Android and WebAssembly.
package exact.app

/**
 * Thread-safe handle that asks Exact to re-read named Contract resources (or all resources of this
 * library). Safe to hold and call from any OS thread or callback; calls after close are no-ops.
 */
class Refresher internal constructor(private val shared: SharedState) {
    fun refresh(source: String) {
        if (source.isNotEmpty()) shared.pushRefreshNames(listOf(source))
    }

    fun refreshMany(sources: Iterable<String>) {
        shared.pushRefreshNames(sources)
    }

    fun refreshMany(vararg sources: String) {
        shared.pushRefreshNames(sources.asList())
    }

    fun refreshAll() {
        shared.pushRefreshAll()
    }
}

/** Returns a thread-safe [Refresher] handle bound to the active open library. */
suspend fun refresher(): Refresher = Refresher(currentCallContext().runtime.shared)

/** Invalidates one Contract resource of this library so Exact re-reads it. */
suspend fun refresh(source: String) {
    if (source.isNotEmpty()) currentCallContext().runtime.shared.pushRefreshNames(listOf(source))
}

/** Invalidates several Contract resources of this library in one batch. */
suspend fun refreshMany(sources: Iterable<String>) {
    currentCallContext().runtime.shared.pushRefreshNames(sources)
}

/** Invalidates several Contract resources of this library in one batch. */
suspend fun refreshMany(vararg sources: String) {
    currentCallContext().runtime.shared.pushRefreshNames(sources.asList())
}

/** Invalidates every Contract resource exported by this library. */
suspend fun refreshAll() {
    currentCallContext().runtime.shared.pushRefreshAll()
}
