// Host-mediated device package calls and event subscriptions used by generated `exact.packages`
// bindings (LLP 1279 step 5c). Shared unchanged between JVM/Android and WebAssembly.
package exact.app

/** Raw decoded reply returned by [Packages.call] for generated package wrappers. */
data class PackageReplyRaw(
    val value: Value,
    val views: List<ByteArray>,
)

internal sealed class PkgEventItem {
    class Item(val payload: Value, val views: List<ByteArray>) : PkgEventItem()
    data object End : PkgEventItem()
    class Failure(val code: String, val message: String) : PkgEventItem()
}

internal class PkgSubState {
    val queue = ArrayDeque<PkgEventItem>()
    var waiter: Waiter<PkgEventItem>? = null
    var ended: Boolean = false
}

/**
 * Subscription to a device package event stream. Read events with [next] (or collect as a `Flow`
 * via `.asFlow()` when `kotlinx.coroutines` is enabled), and call [close] (or `use`) to
 * unsubscribe when done.
 */
class PackageEvents<T> internal constructor(
    private val runtime: Runtime,
    private val shared: SharedState,
    private val subId: Long,
    private val decode: (Value, List<ByteArray>) -> T?,
) : AutoCloseable {
    private var closed = false

    suspend fun next(): T? {
        if (closed) return null
        val ctx = currentCallContextAnyThread()
        if (ctx.runtime !== runtime) return null
        return when (val raw = runtime.services.nextPackageEvent(ctx.callId, subId)) {
            null, PkgEventItem.End -> {
                closed = true
                null
            }
            is PkgEventItem.Failure -> {
                closed = true
                throw ExactError.code(raw.code, raw.message)
            }
            is PkgEventItem.Item -> decode(raw.payload, raw.views)
                ?: throw ExactError.code("E_PROTOCOL", "malformed device package event payload")
        }
    }

    override fun close() {
        if (!closed) {
            closed = true
            shared.scheduleUnsubscribePackage(subId)
        }
    }
}

/** Low-level transport called by generated `exact.packages` wrappers. */
object Packages {
    suspend fun call(
        packageName: String,
        operation: String,
        args: Value,
        views: List<ByteArray> = emptyList(),
    ): PackageReplyRaw {
        val ctx = currentCallContextAnyThread()
        return ctx.runtime.services.packageCall(ctx.callId, packageName, operation, args, views)
    }

    suspend fun <T> subscribe(
        packageName: String,
        event: String,
        args: Value,
        views: List<ByteArray> = emptyList(),
        decode: (Value, List<ByteArray>) -> T?,
    ): PackageEvents<T> {
        val ctx = currentCallContextAnyThread()
        val subId = ctx.runtime.services.packageSubscribe(ctx.callId, packageName, event, args, views)
        return PackageEvents(ctx.runtime, ctx.runtime.shared, subId, decode)
    }

    /** Encodes a binary payload into the package view table and returns its index [Value]. */
    fun encodeBytes(bytes: ByteArray, views: MutableList<ByteArray>): Value {
        val idx = views.size
        views.add(bytes)
        return Value.Number(idx.toDouble())
    }

    /** Decodes a binary payload index [Value] back out of the package reply views. */
    fun decodeBytes(value: Value, views: List<ByteArray>): ByteArray? {
        val idx = value.wholeInt ?: return null
        return if (idx in views.indices) views[idx] else null
    }
}
