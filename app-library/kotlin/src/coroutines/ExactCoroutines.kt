// Optional `kotlinx.coroutines` integration for `app.kt` on Android and JVM (LLP 1279 D6).
//
// Compiled into `exact-coroutines.jar` and staged only when the app uses `kotlinx.coroutines`,
// keeping apps that do not use it at zero extra bytes (P9).
package exact.app

import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Job
import kotlinx.coroutines.Runnable
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlin.coroutines.Continuation
import kotlin.coroutines.ContinuationInterceptor
import kotlin.coroutines.CoroutineContext
import kotlin.coroutines.coroutineContext
import kotlin.time.Duration

/**
 * `kotlinx.coroutines.CoroutineDispatcher` backed by Exact's per-library turn queue.
 *
 * Every `suspend` source runs on this dispatcher. Switching to `Dispatchers.IO` or
 * `Dispatchers.Default` via `withContext(...)` executes off-thread and resumes back onto Exact's
 * turn thread when the block finishes.
 */
class ExactDispatcher internal constructor(
    private val enqueue: (() -> Unit) -> Unit,
    private val isOnTurnThread: () -> Boolean,
) : CoroutineDispatcher() {
    override fun isDispatchNeeded(context: CoroutineContext): Boolean = true

    override fun dispatch(context: CoroutineContext, block: Runnable) {
        enqueue { block.run() }
    }

    /** True when currently running on Exact's turn thread inside a turn. */
    fun isOnExactTurnThread(): Boolean = isOnTurnThread()
}

/** Returns the active [ExactDispatcher] for the current Exact source call. */
suspend fun exactDispatcher(): ExactDispatcher =
    coroutineContext[ContinuationInterceptor] as? ExactDispatcher
        ?: throw ExactError.code("E_CONTEXT", "not inside an Exact coroutine")

/** Turns this [TimerInterval] into a cold [Flow] of monotonic [ExactInstant] ticks. */
fun TimerInterval.asFlow(): Flow<ExactInstant> = flow {
    while (true) {
        val tick = next() ?: break
        emit(tick)
    }
}

/** Cold [Flow] of repeating timer ticks every [period]. */
fun Time.intervalFlow(period: Duration): Flow<ExactInstant> = interval(period).asFlow()

/** Turns an open [LifeStream] into a [Flow] that closes the stream when collection ends. */
fun LifeStream.asFlow(): Flow<LifeEvent> = flow {
    use { stream ->
        while (true) {
            val event = stream.next() ?: break
            emit(event)
        }
    }
}

/** Broadcast lifecycle event [Flow] that subscribes on collection and unsubscribes on exit. */
fun Life.eventsFlow(): Flow<LifeEvent> = flow {
    events().use { stream ->
        while (true) {
            val event = stream.next() ?: break
            emit(event)
        }
    }
}

/** Turns an open [Files.Watcher] into a [Flow] that stops watching when collection ends. */
fun Files.Watcher.asFlow(): Flow<Files.Change> = flow {
    use { watcher ->
        while (true) {
            val change = watcher.next() ?: break
            emit(change)
        }
    }
}

/** Watches [path] as a [Flow] of [Files.Change], stopping the OS watcher when collection ends. */
fun Files.watchFlow(path: String, recursive: Boolean = false): Flow<Files.Change> = flow {
    watch(path, recursive).use { watcher ->
        while (true) {
            val change = watcher.next() ?: break
            emit(change)
        }
    }
}

/** Streams HTTP response body chunks as a cold [Flow], cancelling the stream when collection ends. */
fun Http.StreamReply.asFlow(): Flow<ByteArray> = flow {
    use { reply ->
        while (true) {
            val part = reply.chunk() ?: break
            emit(part)
        }
    }
}

/** Streams background transfer lifecycle events as a [Flow], unsubscribing when collection ends. */
fun Http.TransferEvents.asFlow(): Flow<Http.TransferEvent> = flow {
    use { events ->
        while (true) {
            val ev = events.next() ?: break
            emit(ev)
        }
    }
}

/** Subscribes to background transfer lifecycle events as a [Flow]. */
fun Http.transferEventsFlow(): Flow<Http.TransferEvent> = flow {
    transferEvents().use { events ->
        while (true) {
            val ev = events.next() ?: break
            emit(ev)
        }
    }
}

/** Collects incoming WebSocket frames as a [Flow] until the socket closes. */
fun Socket.asFlow(): Flow<Socket.Message> = flow {
    while (true) {
        val msg = recv() ?: break
        emit(msg)
    }
}

/** Collects incoming WebSocket frames from a split [SocketReceiver] as a [Flow]. */
fun SocketReceiver.asFlow(): Flow<Socket.Message> = flow {
    while (true) {
        val msg = recv() ?: break
        emit(msg)
    }
}

/** Collects device package events as a [Flow], unsubscribing automatically when collection ends. */
fun <T> PackageEvents<T>.asFlow(): Flow<T> = flow {
    use { events ->
        while (true) {
            val item = events.next() ?: break
            emit(item)
        }
    }
}

/** Instantiated reflectively per `Runtime` when `exact-coroutines.jar` is present (P9, P12). */
class ExactCoroutinesBridge : CoroutinesBridge {
    override fun createCallContext(
        enqueue: (() -> Unit) -> Unit,
        isOnTurnThread: () -> Boolean,
        registerCancel: (() -> Unit) -> Unit,
    ): CoroutineContext {
        val job = Job()
        registerCancel { job.cancel() }
        return ExactDispatcher(enqueue, isOnTurnThread) + job
    }

    override suspend fun <T> suspendCancellable(
        register: (Continuation<T>, (() -> Unit) -> Unit) -> Unit,
    ): T = suspendCancellableCoroutine { cont ->
        var cancelAction: (() -> Unit)? = null
        cont.invokeOnCancellation { cancelAction?.invoke() }
        register(cont) { action ->
            cancelAction = action
            if (cont.isCancelled) action()
        }
    }
}
