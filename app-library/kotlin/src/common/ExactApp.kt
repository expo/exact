// Public API for Kotlin app libraries (LLP 1279.000 D2, D3, D5).
// Shared unchanged between the Java runtime (JVM/Android) and browser WebAssembly.
package exact.app

import kotlin.coroutines.coroutineContext

/**
 * An app's sources. The build generates `call` from the app's Contract.
 *
 * Every call runs serially on Exact's turn thread, so instances can hold ordinary mutable fields
 * without locks. Override [close] to signal any background work before Exact waits for threads
 * and kept tables during shutdown.
 */
interface App {
    suspend fun call(source: String, args: List<Value>, tables: List<Table>): Value
    fun close() {}
}

/**
 * Why a source has no value. Any other [Throwable] escaping [App.call] ends the turn with a
 * failure and closes the library.
 */
class ExactError(val code: String, override val message: String) : Exception(message) {
    companion object {
        fun code(code: String, message: String): ExactError = ExactError(code, message)
    }
}

/** HTTP requests executed by Exact on behalf of the active call or session. */
object Http {
    data class Header(val name: String, val value: String)

    sealed class Timeout {
        /** Ends only silence, not a long transfer. */
        data object Idle : Timeout()
        /** No time limit. */
        data object None : Timeout()
        /** Ends the request after this many milliseconds in all. */
        data class Milliseconds(val ms: Long) : Timeout()
    }

    class Request(
        val method: String,
        val url: String,
        val headers: List<Header> = emptyList(),
        val body: ByteArray? = null,
        val timeout: Timeout = Timeout.Idle,
    ) {
        fun header(name: String, value: String): Request =
            Request(method, url, headers + Header(name, value), body, timeout)

        fun body(body: ByteArray): Request = Request(method, url, headers, body, timeout)

        fun body(body: String): Request = Request(method, url, headers, body.encodeToByteArray(), timeout)

        fun timeout(milliseconds: Long): Request =
            Request(method, url, headers, body, Timeout.Milliseconds(maxOf(1L, milliseconds)))

        fun noTimeout(): Request = Request(method, url, headers, body, Timeout.None)

        suspend fun send(): Reply = Http.send(method, url, headers, body, timeout)
    }

    class Reply(
        val status: Int,
        val headers: List<Header> = emptyList(),
        val body: ByteArray,
    ) {
        /** Finds the first header whose name matches without regard to ASCII case. */
        fun header(name: String): String? {
            for (header in headers) {
                if (asciiEqualsIgnoreCase(header.name, name)) return header.value
            }
            return null
        }

        override fun equals(other: Any?): Boolean =
            other is Reply && status == other.status && headers == other.headers && body.contentEquals(other.body)

        override fun hashCode(): Int = (31 * status + headers.hashCode()) * 31 + body.contentHashCode()
    }

    fun request(method: String, url: String): Request = Request(method, url)

    fun get(url: String): Request = Request("GET", url)

    fun post(url: String, body: ByteArray): Request = Request("POST", url, emptyList(), body)

    fun post(url: String, body: String): Request = Request("POST", url, emptyList(), body.encodeToByteArray())

    suspend fun send(
        method: String,
        url: String,
        headers: List<Header> = emptyList(),
        body: ByteArray? = null,
        timeout: Timeout = Timeout.Idle,
    ): Reply {
        val ctx = currentCallContext()
        return ctx.runtime.send(ctx.callId, method, url, headers, body, timeout)
    }
}

private fun asciiEqualsIgnoreCase(a: String, b: String): Boolean {
    if (a.length != b.length) return false
    for (i in 0 until a.length) {
        var ca = a[i].code
        var cb = b[i].code
        if (ca in 65..90) ca += 32
        if (cb in 65..90) cb += 32
        if (ca != cb) return false
    }
    return true
}

/** Closes this library after the current turn. The next call opens a new one. */
suspend fun reopen() {
    currentCallContext().runtime.requestReopen()
}

/** Yields the current coroutine to a later wave or turn so other calls are never starved. */
suspend fun yield() {
    val ctx = currentCallContext()
    ctx.runtime.yieldCall(ctx.callId)
}

/** A child coroutine running on the library's turn thread under the active call. */
class Deferred<T> internal constructor(
    private val runtime: Runtime,
    internal val childState: CallState,
    private val parentState: CallState,
) {
    private var completed = false
    internal var awaited = false
        private set
    private var result: Result<T>? = null
    private var waiters: MutableList<Waiter<T>>? = null

    internal fun complete(value: Result<T>) {
        if (completed) return
        completed = true
        result = value
        val pending = waiters ?: return
        waiters = null
        var delivered = false
        for (w in pending) {
            if (w.resolve(value)) delivered = true
        }
        if (delivered) {
            awaited = true
            parentState.children.remove(this)
        }
    }

    internal fun completeCancelled() {
        if (!completed) {
            complete(Result.failure(CallCancelledException()))
        } else if (!awaited) {
            val unawaited = result?.getOrNull()
            if (unawaited is Kept) {
                awaited = true
                result = Result.failure(CallCancelledException())
                unawaited.close()
            }
        }
    }

    fun cancel() {
        childState.cancel()
        completeCancelled()
    }

    suspend fun await(): T {
        val ctx = currentCallContext()
        if (ctx.runtime !== runtime) {
            throw ExactError("E_CONTEXT", "cannot await a deferred from another library")
        }
        ctx.runtime.checkNotCancelled(ctx.callId)
        if (completed) {
            awaited = true
            parentState.children.remove(this)
            return result!!.getOrThrow()
        }
        val w = Waiter<T>()
        val list = waiters ?: ArrayList<Waiter<T>>(1).also { waiters = it }
        list.add(w)
        try {
            return runtime.awaitWaiter(ctx.callId, w)
        } finally {
            waiters?.remove(w)
        }
    }
}

/** Starts a child coroutine on the library's turn thread scoped to the active call. */
suspend fun <T> async(block: suspend () -> T): Deferred<T> {
    val ctx = currentCallContext()
    return ctx.runtime.startChild(ctx.callId, block)
}

/** Structured concurrency scope that cancels its unfinished children on failure or exit. */
class CoroutineScope internal constructor(private val runtime: Runtime, private val callId: Long) {
    private val launched = ArrayList<Deferred<*>>()

    fun <T> async(block: suspend () -> T): Deferred<T> {
        val child = runtime.startChild(callId, block)
        launched.add(child)
        return child
    }

    internal fun cancelAll() {
        for (child in launched) child.cancel()
        launched.clear()
    }
}

/** Awaits every deferred in the collection in order, returning their values. */
suspend fun <T> Collection<Deferred<T>>.awaitAll(): List<T> {
    val out = ArrayList<T>(size)
    for (item in this) out.add(item.await())
    return out
}

/** Runs [block] in a structured [CoroutineScope]; cancels remaining children if [block] throws. */
suspend fun <T> coroutineScope(block: suspend CoroutineScope.() -> T): T {
    val ctx = currentCallContext()
    val scope = CoroutineScope(ctx.runtime, ctx.callId)
    return try {
        scope.block()
    } catch (t: Throwable) {
        scope.cancelAll()
        throw t
    }
}

/**
 * Starts work owned by the open library rather than by the active call (LLP 1279.000 D3).
 * Requests started inside [block] name the session as their cause, outlive the call that spawned
 * them, and are cancelled when the library closes.
 */
suspend fun spawn(block: suspend () -> Unit) {
    val ctx = currentCallContext()
    ctx.runtime.startSpawned(block)
}

/** Opt-in marker for read-only test hooks in `exact.app`. */
@RequiresOptIn(level = RequiresOptIn.Level.ERROR)
@Retention(AnnotationRetention.BINARY)
annotation class ExactTestingApi

/** Number of dispatcher tasks run during the previous turn of this opening (tests only). */
@ExactTestingApi
suspend fun lastTurnJobCount(): Int = currentCallContext().runtime.lastTurnJobCount

/** One entry in a library's `exports` list. */
data class Export(val isFunction: Boolean, val name: String, val digest: String) {
    companion object {
        fun source(name: String, digest: String): Export = Export(false, name, digest)
        fun function(name: String, digest: String): Export = Export(true, name, digest)

        fun encode(exports: List<Export>): ByteArray {
            val list = exports.map { export ->
                Value.List(
                    listOf(
                        Value.Number(
                            (if (export.isFunction) Abi.EXPORT_FUNCTION else Abi.EXPORT_SOURCE).toDouble()
                        ),
                        Value.Text(export.name),
                        Value.Text(export.digest),
                    )
                )
            }
            return Value.List(list).encoded()
        }
    }
}

/** Exported sources and factory for an [App] type, named once in `app.kt` with [exactExport]. */
class AppExport(
    val sources: List<String>,
    val makeApp: (Boolean) -> App,
) {
    fun encodedExports(): ByteArray =
        Export.encode(sources.map { Export.source(it, "") })
}

/** Names the [App] constructor and its exported sources once in `app.kt`. */
fun exactExport(makeApp: (Boolean) -> App, vararg sources: String): AppExport =
    AppExport(sources.toList(), makeApp)

internal suspend fun currentCallContext(): CallContext {
    val ctx = coroutineContext[CallContext]
        ?: throw ExactError("E_CONTEXT", "only the code of a source can do this, on the library's thread")
    if (!ctx.runtime.shared.isOnTurnThread()) {
        throw ExactError("E_CONTEXT", "only the code of a source can do this, on the library's thread")
    }
    return ctx
}

internal object Abi {
    const val VERSION = 1
    const val SESSION = 0L
    const val LIMIT_RECORDS = 4096
    const val LIMIT_BYTES = 16 shl 20

    const val EXPORT_SOURCE = 1
    const val EXPORT_FUNCTION = 2

    const val EVENT_OPENED = 1
    const val EVENT_CALL = 2
    const val EVENT_DROPPED = 3
    const val EVENT_REPLY = 4
    const val EVENT_REPLY_FAILED = 5
    const val EVENT_KEPT = 6

    const val WORK_ANSWER = 1
    const val WORK_FAIL = 2
    const val WORK_SEND = 3
    const val WORK_KEEP = 4
    const val WORK_RELEASE = 5
    const val WORK_AGAIN = 6
    const val WORK_REOPEN = 7

    const val TAG_NUMBER = 0
    const val TAG_BOOL = 1
    const val TAG_TEXT = 2
    const val TAG_UNIT = 3
    const val TAG_NONE = 4
    const val TAG_SOME = 5
    const val TAG_LIST = 6
    const val TAG_RECORD = 7
}
