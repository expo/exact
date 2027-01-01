// Exact-held services for app.kt: OS / test-clock timers, clock, random, app life streams and
// background finish tasks, grants-checked secrets and hardware keys, app folders, assets,
// user-picked file leases, OS file watchers, and scheduled headless background work
// (LLP 1279 step 5). Shared between JVM/Android and WebAssembly.
package exact.app

import kotlin.time.Duration
import kotlin.time.Duration.Companion.milliseconds
import kotlin.time.Duration.Companion.nanoseconds

// --- Time, Timers, Clock, Random ---

/** Monotonic point in time following Exact's session or `exact test` clock (`EXACT_CLOCK`). */
data class ExactInstant(val nanoseconds: Long) : Comparable<ExactInstant> {
    suspend fun elapsedNanoseconds(): Long {
        val cur = monoNs()
        return if (cur >= nanoseconds) cur - nanoseconds else 0L
    }

    suspend fun elapsedMilliseconds(): Long = elapsedNanoseconds() / 1_000_000L

    suspend fun elapsed(): Duration = elapsedNanoseconds().nanoseconds

    fun durationSince(earlier: ExactInstant): Duration =
        (if (nanoseconds >= earlier.nanoseconds) nanoseconds - earlier.nanoseconds else 0L).nanoseconds

    operator fun plus(duration: Duration): ExactInstant {
        val ns = durationToNanos(duration)
        return ExactInstant(nanoseconds + ns)
    }

    override fun compareTo(other: ExactInstant): Int = nanoseconds.compareTo(other.nanoseconds)

    companion object {
        suspend fun now(): ExactInstant = ExactInstant(monoNs())
    }
}

/** Thrown by [withTimeout] / [Time.timeout] when the deadline elapses before completion. */
class ExactTimeoutException(message: String = "operation timed out") : Exception(message)

private fun durationParts(duration: Duration): Pair<Long, Long> {
    val totalNs = durationToNanos(duration)
    if (totalNs <= 0L) return Pair(0L, 0L)
    return Pair(totalNs / 1_000_000_000L, totalNs % 1_000_000_000L)
}

private fun durationToNanos(duration: Duration): Long {
    if (duration <= Duration.ZERO) return 0L
    val ns = duration.inWholeNanoseconds
    return if (ns < 0L) 0L else ns
}

private fun durationToMs(duration: Duration): Long {
    if (duration <= Duration.ZERO) return 0L
    val ms = duration.inWholeMilliseconds
    return if (ms < 0L) 0L else ms
}

/** Sleeps following the host timer or `exact test` clock, clearing the timer on cancellation. */
suspend fun sleep(duration: Duration) {
    val ctx = currentCallContext()
    val (secs, nanos) = durationParts(duration)
    ctx.runtime.services.sleep(ctx.callId, secs, nanos)
}

/** Sleeps for [ms] milliseconds following the host timer or `exact test` clock. */
suspend fun sleepMs(ms: Long) {
    val ctx = currentCallContext()
    val safe = if (ms < 0L) 0L else ms
    ctx.runtime.services.sleep(ctx.callId, safe / 1000L, (safe % 1000L) * 1_000_000L)
}

/**
 * Repeating timer ticking every [period]. If the process slept past multiple periods, jumps
 * forward instead of bursting. Wrap with `.asFlow()` when using `kotlinx.coroutines`.
 */
class TimerInterval(val period: Duration) {
    private val periodNs: Long = durationToNanos(period)
    private var nextDueNs: Long? = null

    suspend fun next(): ExactInstant? {
        val ctx = currentCallContext()
        if (ctx.runtime.isCancelled(ctx.callId)) return null
        val now = monoNs()
        val prev = nextDueNs
        val target = if (prev != null) prev + periodNs else now + periodNs
        val waitNs = if (target > now) target - now else 0L
        try {
            ctx.runtime.services.sleep(
                ctx.callId,
                waitNs / 1_000_000_000L,
                waitNs % 1_000_000_000L,
            )
        } catch (_: CallCancelledException) {
            return null
        }
        val fired = monoNs()
        nextDueNs = if (fired >= target + periodNs) fired else target
        return ExactInstant(fired)
    }
}

fun interval(period: Duration): TimerInterval = TimerInterval(period)

fun intervalMs(ms: Long): TimerInterval = TimerInterval((if (ms < 0L) 0L else ms).milliseconds)

/**
 * Races [block] against [duration] on Exact's turn thread, cancelling the loser and clearing the
 * OS timer immediately when [block] wins.
 */
suspend fun <T> withTimeout(duration: Duration, block: suspend () -> T): T {
    val ctx = currentCallContext()
    ctx.runtime.checkNotCancelled(ctx.callId)
    val (secs, nanos) = durationParts(duration)
    val rt = ctx.runtime
    val shared = rt.shared
    val race = Waiter<T>()
    val (tid, timerWaiter) = rt.services.armTimer(ctx.callId, secs, nanos)

    val opTask = rt.startChild(ctx.callId) {
        try {
            val value = block()
            if (race.resolve(Result.success(value))) {
                shared.scheduleTimerClear(tid)
            }
        } catch (t: Throwable) {
            if (race.resolve(Result.failure(t))) {
                shared.scheduleTimerClear(tid)
            }
        }
    }

    val timerTask = rt.startChild(ctx.callId) {
        try {
            rt.awaitWaiter(ctx.callId, timerWaiter) {
                shared.scheduleTimerClear(tid)
            }
            // What arrived in this turn wins over the time limit: `block` may already hold bytes
            // that nothing can read again.
            rt.yieldCall(ctx.callId)
            if (race.resolve(Result.failure(ExactTimeoutException()))) {
                opTask.cancel()
            }
        } catch (_: Throwable) {
            // Timer cleared or cancelled.
        }
    }

    return try {
        val out = rt.awaitWaiter(ctx.callId, race) {
            opTask.cancel()
            timerTask.cancel()
            shared.scheduleTimerClear(tid)
        }
        timerTask.cancel()
        out
    } catch (t: Throwable) {
        opTask.cancel()
        timerTask.cancel()
        shared.scheduleTimerClear(tid)
        throw t
    }
}

/** Races [block] against [ms] milliseconds on Exact's turn thread. */
suspend fun <T> withTimeoutMs(ms: Long, block: suspend () -> T): T =
    withTimeout((if (ms < 0L) 0L else ms).milliseconds, block)

/** Current wall-clock milliseconds since Unix epoch following the host or `exact test` clock. */
suspend fun nowMs(): Long {
    val svc = currentCallContext().runtime.services
    if (svc.hasClock) {
        return svc.wallSecs * 1000L + (svc.wallNanos / 1_000_000L)
    }
    return platformWallTimeMs()
}

/** Current monotonic nanoseconds since library open following the host or `exact test` clock. */
suspend fun monoNs(): Long {
    val svc = currentCallContext().runtime.services
    return svc.monoSecs * 1_000_000_000L + svc.monoNanos
}

/** Draws `count` cryptographically secure random bytes, which follow the test's seed in `exact test`. */
suspend fun randomBytes(count: Int): ByteArray {
    val random = currentCallContext().runtime.services.random
    if (!random.seeded) throw ExactError("E_RANDOM", "Exact gave this app no random seed")
    return random.bytes(count)
}

/** Namespace mirror for timers, clock, and randomness (`Time.sleep`, `Time.timeout`, etc.). */
object Time {
    suspend fun nowMs(): Long = exact.app.nowMs()
    suspend fun monoNs(): Long = exact.app.monoNs()
    suspend fun instant(): ExactInstant = ExactInstant.now()
    suspend fun sleep(duration: Duration) = exact.app.sleep(duration)
    suspend fun sleepMs(ms: Long) = exact.app.sleepMs(ms)
    fun interval(period: Duration): TimerInterval = exact.app.interval(period)
    fun intervalMs(ms: Long): TimerInterval = exact.app.intervalMs(ms)
    suspend fun <T> timeout(duration: Duration, block: suspend () -> T): T =
        exact.app.withTimeout(duration, block)
    suspend fun <T> timeoutMs(ms: Long, block: suspend () -> T): T =
        exact.app.withTimeoutMs(ms, block)
}

// --- App Life ---

enum class LifeState { FOREGROUND, BACKGROUND }

sealed class LifeEvent {
    data object Foreground : LifeEvent()
    data object Background : LifeEvent()
    data object MemoryWarning : LifeEvent()
    data class TaskExpiring(val taskId: Long) : LifeEvent()

    companion object {
        internal fun fromWire(kind: Int, taskId: Long): LifeEvent? = when (kind) {
            Abi.LIFE_FOREGROUND -> Foreground
            Abi.LIFE_BACKGROUND -> Background
            Abi.LIFE_MEMORY_WARNING -> MemoryWarning
            Abi.LIFE_TASK_EXPIRING -> TaskExpiring(taskId)
            else -> null
        }
    }
}

/**
 * Broadcast subscription to app lifecycle events. Each subscriber receives every event delivered
 * after subscribing until [close] is called or the library closes. Wrap with `.asFlow()` when
 * using `kotlinx.coroutines`.
 */
class LifeStream internal constructor(
    private val subId: Long,
    private val runtime: Runtime,
) : AutoCloseable {
    private val lock = PlatformLock()
    private var closed = false

    suspend fun next(): LifeEvent? {
        val ctx = currentCallContext()
        if (ctx.runtime !== runtime) return null
        return runtime.services.nextLifeEvent(ctx.callId, subId)
    }

    override fun close() {
        val shouldUnsub = lock.withLock {
            if (closed) false else {
                closed = true
                true
            }
        }
        if (shouldUnsub) {
            runtime.shared.scheduleUnsubscribeLife(subId)
        }
    }
}

/** Active OS background finish task begun with [Life.beginBackgroundTask]. Call [end] or use `use {}`. */
class BackgroundTask internal constructor(
    val id: Long,
    val remainingMs: Long?,
    private val shared: SharedState,
) : AutoCloseable {
    private val lock = PlatformLock()
    private var ended = false

    val remaining: Duration? get() = remainingMs?.milliseconds

    fun end() {
        val shouldEnd = lock.withLock {
            if (ended) false else {
                ended = true
                true
            }
        }
        if (shouldEnd) {
            shared.scheduleLifeEndTask(id)
        }
    }

    override fun close() = end()
}

object Life {
    suspend fun state(): LifeState = currentCallContext().runtime.services.lifeState

    /** Subscribes to the app's lifecycle events as a broadcast [LifeStream]. */
    suspend fun events(): LifeStream {
        val rt = currentCallContext().runtime
        val subId = rt.services.subscribeLife()
        return LifeStream(subId, rt)
    }

    /** Asks the OS for extra background finish time. Close or call [BackgroundTask.end] when done. */
    suspend fun beginBackgroundTask(name: String): BackgroundTask {
        val ctx = currentCallContext()
        val info = ctx.runtime.services.beginLifeTask(ctx.callId, name)
        return BackgroundTask(info.id, info.remainingMs, ctx.runtime.shared)
    }

    /** Ends a host background finish task by raw id. */
    suspend fun endBackgroundTask(id: Long) {
        currentCallContext().runtime.services.emitEndLifeTask(id)
    }
}

// --- Secrets and Hardware Keys ---

object Secrets {
    enum class Accessible(internal val wire: Int) {
        AFTER_FIRST_UNLOCK_THIS_DEVICE_ONLY(Abi.SECRET_ACCESSIBLE_AFTER_FIRST_UNLOCK_THIS_DEVICE_ONLY),
        AFTER_FIRST_UNLOCK(Abi.SECRET_ACCESSIBLE_AFTER_FIRST_UNLOCK),
        WHEN_UNLOCKED_THIS_DEVICE_ONLY(Abi.SECRET_ACCESSIBLE_WHEN_UNLOCKED_THIS_DEVICE_ONLY),
        WHEN_UNLOCKED(Abi.SECRET_ACCESSIBLE_WHEN_UNLOCKED),
        WHEN_PASSCODE_SET_THIS_DEVICE_ONLY(Abi.SECRET_ACCESSIBLE_WHEN_PASSCODE_SET_THIS_DEVICE_ONLY),
    }

    enum class UnlockPolicy(internal val wire: Int) {
        NONE(Abi.SECRET_UNLOCK_NONE),
        USER_PRESENCE(Abi.SECRET_UNLOCK_USER_PRESENCE),
        BIOMETRY_ANY(Abi.SECRET_UNLOCK_BIOMETRY_ANY),
        BIOMETRY_CURRENT_SET(Abi.SECRET_UNLOCK_BIOMETRY_CURRENT_SET),
        DEVICE_PASSCODE(Abi.SECRET_UNLOCK_DEVICE_PASSCODE),
    }

    data class Options(
        val accessible: Accessible = Accessible.AFTER_FIRST_UNLOCK_THIS_DEVICE_ONLY,
        val unlock: UnlockPolicy = UnlockPolicy.NONE,
        val prompt: String? = null,
        val accessGroup: String? = null,
    ) {
        internal fun encode(): Value = Value.List(
            listOf(
                Value.Number(accessible.wire.toDouble()),
                Value.Number(unlock.wire.toDouble()),
                if (prompt != null) Value.some(Value.Text(prompt)) else Value.none,
                if (accessGroup != null) Value.some(Value.Text(accessGroup)) else Value.none,
            )
        )
    }

    suspend fun read(key: String, options: Options = Options()): ByteArray? {
        val ctx = currentCallContext()
        val reply = ctx.runtime.services.secretOp(
            ctx.callId, Abi.SECRET_READ, key, null, options.encode()
        )
        return if (reply.meta.bool == true) reply.data ?: ByteArray(0) else null
    }

    suspend fun readString(key: String, options: Options = Options()): String? {
        val bytes = read(key, options) ?: return null
        return try {
            bytes.decodeToString(throwOnInvalidSequence = true)
        } catch (_: Exception) {
            throw ExactError("E_UTF8", "secret bytes are not valid UTF-8")
        }
    }

    suspend fun write(key: String, bytes: ByteArray, options: Options = Options()) {
        val ctx = currentCallContext()
        ctx.runtime.services.secretOp(ctx.callId, Abi.SECRET_WRITE, key, bytes, options.encode())
    }

    suspend fun write(key: String, string: String, options: Options = Options()) {
        write(key, string.encodeToByteArray(), options)
    }

    suspend fun delete(key: String, options: Options = Options()) {
        val ctx = currentCallContext()
        ctx.runtime.services.secretOp(ctx.callId, Abi.SECRET_DELETE, key, null, options.encode())
    }

    /** Hardware-backed P-256 keys (Android Keystore TEE/StrongBox) whose private material stays in hardware. */
    object Keys {
        data class KeyOptions(
            val accessible: Accessible = Accessible.AFTER_FIRST_UNLOCK_THIS_DEVICE_ONLY,
            val unlock: UnlockPolicy = UnlockPolicy.NONE,
            val prompt: String? = null,
            val accessGroup: String? = null,
            val requireHardware: Boolean = false,
        ) {
            internal fun encode(): Value = Value.List(
                listOf(
                    Value.Number(accessible.wire.toDouble()),
                    Value.Number(unlock.wire.toDouble()),
                    if (prompt != null) Value.some(Value.Text(prompt)) else Value.none,
                    if (accessGroup != null) Value.some(Value.Text(accessGroup)) else Value.none,
                    Value.Bool(requireHardware),
                )
            )
        }

        class KeyInfo(
            val algorithm: String,
            val publicKey: ByteArray,
            val hardwareBacked: Boolean,
            val strongBox: Boolean,
        ) {
            override fun equals(other: Any?): Boolean =
                other is KeyInfo &&
                    algorithm == other.algorithm &&
                    publicKey.contentEquals(other.publicKey) &&
                    hardwareBacked == other.hardwareBacked &&
                    strongBox == other.strongBox

            override fun hashCode(): Int {
                var result = algorithm.hashCode()
                result = 31 * result + publicKey.contentHashCode()
                result = 31 * result + hardwareBacked.hashCode()
                result = 31 * result + strongBox.hashCode()
                return result
            }
        }

        private fun decodeKeyInfo(meta: Value, data: ByteArray?): KeyInfo {
            val items = (meta as? Value.List)?.items
                ?: throw ExactError("E_PROTOCOL", "invalid key metadata")
            if (items.size != 3) throw ExactError("E_PROTOCOL", "invalid key metadata length")
            val algorithm = items[0].text
                ?: throw ExactError("E_PROTOCOL", "missing key algorithm")
            return KeyInfo(
                algorithm = algorithm,
                publicKey = data ?: ByteArray(0),
                hardwareBacked = items[1].bool == true,
                strongBox = items[2].bool == true,
            )
        }

        suspend fun make(name: String, options: KeyOptions = KeyOptions()): KeyInfo {
            val ctx = currentCallContext()
            val reply = ctx.runtime.services.secretOp(
                ctx.callId, Abi.SECRET_KEY_MAKE, name, null, options.encode()
            )
            return decodeKeyInfo(reply.meta, reply.data)
        }

        suspend fun publicKey(name: String, options: KeyOptions = KeyOptions()): KeyInfo? {
            val ctx = currentCallContext()
            val reply = ctx.runtime.services.secretOp(
                ctx.callId, Abi.SECRET_KEY_PUBLIC, name, null, options.encode()
            )
            val meta = reply.meta
            if (meta is Value.Option) {
                val inner = meta.value ?: return null
                return decodeKeyInfo(inner, reply.data)
            }
            return decodeKeyInfo(meta, reply.data)
        }

        suspend fun sign(name: String, data: ByteArray, options: KeyOptions = KeyOptions()): ByteArray {
            val ctx = currentCallContext()
            val reply = ctx.runtime.services.secretOp(
                ctx.callId, Abi.SECRET_KEY_SIGN, name, data, options.encode()
            )
            return reply.data ?: ByteArray(0)
        }

        suspend fun decrypt(
            name: String,
            ciphertext: ByteArray,
            options: KeyOptions = KeyOptions(),
        ): ByteArray {
            val ctx = currentCallContext()
            val reply = ctx.runtime.services.secretOp(
                ctx.callId, Abi.SECRET_KEY_DECRYPT, name, ciphertext, options.encode()
            )
            return reply.data ?: ByteArray(0)
        }

        suspend fun agree(
            name: String,
            peerPublicKey: ByteArray,
            options: KeyOptions = KeyOptions(),
        ): ByteArray {
            val ctx = currentCallContext()
            val reply = ctx.runtime.services.secretOp(
                ctx.callId, Abi.SECRET_KEY_AGREE, name, peerPublicKey, options.encode()
            )
            return reply.data ?: ByteArray(0)
        }

        suspend fun delete(name: String, options: KeyOptions = KeyOptions()) {
            val ctx = currentCallContext()
            ctx.runtime.services.secretOp(
                ctx.callId, Abi.SECRET_KEY_DELETE, name, null, options.encode()
            )
        }
    }
}

// --- Files, Picked Leases, Watchers, and Private Storage ---

object Files {
    data class Dirs(
        val data: String,
        val caches: String,
        val temp: String,
        val shared: String?,
        val assets: String?,
    )

    data class PickOptions(
        val directory: Boolean = false,
        val multiple: Boolean = false,
        val writable: Boolean = false,
        val types: List<String> = emptyList(),
    )

    data class Picked(
        val token: String,
        val name: String,
        val isDir: Boolean,
        val path: String?,
    )

    /** Active OS access lease for a picked file or folder. Call [close] or use `use {}`. */
    class PickedHandle internal constructor(
        val leaseId: Long,
        val path: String?,
        val fd: Int?,
        private val shared: SharedState,
    ) : AutoCloseable {
        private val lock = PlatformLock()
        private var closed = false

        override fun close() {
            val shouldClose = lock.withLock {
                if (closed) false else {
                    closed = true
                    true
                }
            }
            if (shouldClose && leaseId != 0L) {
                shared.scheduleClosePicked(leaseId)
            }
        }
    }

    enum class ChangeKind {
        CREATED,
        MODIFIED,
        REMOVED,
        RENAMED,
        RESCAN;

        companion object {
            internal fun fromWire(code: Int): ChangeKind? = when (code) {
                Abi.FILE_CHANGE_CREATED -> CREATED
                Abi.FILE_CHANGE_MODIFIED -> MODIFIED
                Abi.FILE_CHANGE_REMOVED -> REMOVED
                Abi.FILE_CHANGE_RENAMED -> RENAMED
                Abi.FILE_CHANGE_RESCAN -> RESCAN
                else -> null
            }
        }
    }

    data class Change(val kind: ChangeKind, val path: String)

    /** Active OS path watcher. Call [close] or use `use {}`; wrap with `.asFlow()` for Flow. */
    class Watcher internal constructor(
        private val watchId: Long,
        private val runtime: Runtime,
    ) : AutoCloseable {
        private val lock = PlatformLock()
        private var stopped = false

        suspend fun next(): Change? {
            val ctx = currentCallContext()
            if (ctx.runtime !== runtime) return null
            return runtime.services.nextWatchChange(ctx.callId, watchId)
        }

        override fun close() {
            val shouldStop = lock.withLock {
                if (stopped) false else {
                    stopped = true
                    true
                }
            }
            if (shouldStop && watchId != 0L) {
                runtime.shared.scheduleStopWatch(watchId)
            }
        }
    }

    suspend fun dirs(): Dirs {
        val ctx = currentCallContext()
        val reply = ctx.runtime.services.fileOp(ctx.callId, Abi.FILE_DIRS, "", null, Value.Unit)
        val items = (reply.meta as? Value.List)?.items
            ?: throw ExactError("E_PROTOCOL", "invalid dirs reply")
        if (items.size != 5) throw ExactError("E_PROTOCOL", "invalid dirs reply length")
        val optStr = { v: Value -> if (v is Value.Option) v.value?.text else null }
        return Dirs(
            data = items[0].text ?: "",
            caches = items[1].text ?: "",
            temp = items[2].text ?: "",
            shared = optStr(items[3]),
            assets = optStr(items[4]),
        )
    }

    suspend fun asset(path: String): ByteArray {
        val ctx = currentCallContext()
        val reply = ctx.runtime.services.fileOp(ctx.callId, Abi.FILE_ASSET, path, null, Value.Unit)
        return reply.data ?: ByteArray(0)
    }

    suspend fun assetString(path: String): String {
        val bytes = asset(path)
        return try {
            bytes.decodeToString(throwOnInvalidSequence = true)
        } catch (_: Exception) {
            throw ExactError("E_UTF8", "asset bytes are not valid UTF-8")
        }
    }

    suspend fun pick(options: PickOptions = PickOptions()): List<Picked> {
        val ctx = currentCallContext()
        val extra = Value.List(
            listOf(
                Value.Bool(options.directory),
                Value.Bool(options.multiple),
                Value.List(options.types.map { Value.Text(it) }),
                Value.Bool(options.writable),
            )
        )
        val reply = ctx.runtime.services.fileOp(ctx.callId, Abi.FILE_PICK, "", null, extra)
        val rows = (reply.meta as? Value.List)?.items
            ?: throw ExactError("E_PROTOCOL", "invalid pick reply")
        val out = ArrayList<Picked>(rows.size)
        for (row in rows) {
            val fields = (row as? Value.List)?.items
                ?: throw ExactError("E_PROTOCOL", "invalid picked item")
            if (fields.size != 4) throw ExactError("E_PROTOCOL", "invalid picked item length")
            val optPath = (fields[3] as? Value.Option)?.value?.text
            out.add(
                Picked(
                    token = fields[0].text ?: "",
                    name = fields[1].text ?: "",
                    isDir = fields[2].bool == true,
                    path = optPath,
                )
            )
        }
        return out
    }

    suspend fun openPicked(token: String, writable: Boolean = false): PickedHandle {
        val ctx = currentCallContext()
        val reply = ctx.runtime.services.fileOp(
            ctx.callId, Abi.FILE_OPEN_PICKED, token, null, Value.Bool(writable)
        )
        val fields = (reply.meta as? Value.List)?.items
            ?: throw ExactError("E_PROTOCOL", "invalid openPicked reply")
        if (fields.size != 3) throw ExactError("E_PROTOCOL", "invalid openPicked reply length")
        val leaseId = fields[0].whole ?: 0L
        val path = (fields[1] as? Value.Option)?.value?.text
        val fd = (fields[2] as? Value.Option)?.value?.number?.toInt()
        return PickedHandle(leaseId, path, fd, ctx.runtime.shared)
    }

    suspend fun watch(path: String, recursive: Boolean = false): Watcher {
        val ctx = currentCallContext()
        val reply = ctx.runtime.services.fileOp(
            ctx.callId, Abi.FILE_WATCH_START, path, null, Value.Bool(recursive)
        )
        val watchId = reply.meta.whole
        if (watchId == null || watchId <= 0L) {
            throw ExactError("E_PROTOCOL", "invalid watch id")
        }
        ctx.runtime.services.registerWatch(watchId)
        return Watcher(watchId, ctx.runtime)
    }

    /** Cross-platform app-private file storage (OPFS on the web, `dirs.data` on native/test). */
    object Private {
        suspend fun read(path: String): ByteArray? {
            val ctx = currentCallContext()
            val reply = ctx.runtime.services.fileOp(
                ctx.callId, Abi.FILE_PRIVATE_READ, path, null, Value.Unit
            )
            return if (reply.meta.bool == true) reply.data ?: ByteArray(0) else null
        }

        suspend fun readString(path: String): String? {
            val bytes = read(path) ?: return null
            return try {
                bytes.decodeToString(throwOnInvalidSequence = true)
            } catch (_: Exception) {
                throw ExactError("E_UTF8", "private file bytes are not valid UTF-8")
            }
        }

        suspend fun write(path: String, bytes: ByteArray) {
            val ctx = currentCallContext()
            ctx.runtime.services.fileOp(ctx.callId, Abi.FILE_PRIVATE_WRITE, path, bytes, Value.Unit)
        }

        suspend fun write(path: String, string: String) {
            write(path, string.encodeToByteArray())
        }

        suspend fun remove(path: String) {
            val ctx = currentCallContext()
            ctx.runtime.services.fileOp(ctx.callId, Abi.FILE_PRIVATE_REMOVE, path, null, Value.Unit)
        }

        suspend fun list(dir: String = ""): List<String> {
            val ctx = currentCallContext()
            val reply = ctx.runtime.services.fileOp(
                ctx.callId, Abi.FILE_PRIVATE_LIST, dir, null, Value.Unit
            )
            val items = (reply.meta as? Value.List)?.items
                ?: throw ExactError("E_PROTOCOL", "invalid private list reply")
            return items.map { item ->
                item.text ?: throw ExactError("E_PROTOCOL", "invalid entry name")
            }
        }
    }
}

// --- Background Work ---

object Background {
    enum class TaskKind(val wire: String) {
        REFRESH("refresh"),
        PROCESSING("processing"),
    }

    data class Availability(val lifetime: String, val reason: String)

    data class TaskSpec(
        val kind: TaskKind,
        val source: String,
        val earliestMs: Long? = null,
        val requiresNetwork: Boolean = false,
        val requiresPower: Boolean = false,
    ) {
        companion object {
            fun refresh(
                source: String,
                earliest: Duration? = null,
                earliestMs: Long? = null,
                requiresNetwork: Boolean = false,
                requiresPower: Boolean = false,
            ): TaskSpec = TaskSpec(
                kind = TaskKind.REFRESH,
                source = source,
                earliestMs = earliestMs ?: earliest?.let(::durationToMs),
                requiresNetwork = requiresNetwork,
                requiresPower = requiresPower,
            )

            fun processing(
                source: String,
                earliest: Duration? = null,
                earliestMs: Long? = null,
                requiresNetwork: Boolean = false,
                requiresPower: Boolean = false,
            ): TaskSpec = TaskSpec(
                kind = TaskKind.PROCESSING,
                source = source,
                earliestMs = earliestMs ?: earliest?.let(::durationToMs),
                requiresNetwork = requiresNetwork,
                requiresPower = requiresPower,
            )
        }
    }

    data class RequestSpec(
        val earliestMs: Long? = null,
        val requiresNetwork: Boolean = false,
        val requiresPower: Boolean = false,
    ) {
        companion object {
            fun of(
                earliest: Duration? = null,
                earliestMs: Long? = null,
                requiresNetwork: Boolean = false,
                requiresPower: Boolean = false,
            ): RequestSpec = RequestSpec(
                earliestMs = earliestMs ?: earliest?.let(::durationToMs),
                requiresNetwork = requiresNetwork,
                requiresPower = requiresPower,
            )
        }
    }

    suspend fun availability(): Availability {
        val ctx = currentCallContext()
        val value = ctx.runtime.services.bgOp(ctx.callId, Abi.BG_AVAILABILITY, "", Value.Unit)
        val items = (value as? Value.List)?.items
            ?: throw ExactError("E_PROTOCOL", "invalid background availability")
        if (items.size != 2) throw ExactError("E_PROTOCOL", "invalid availability length")
        return Availability(
            lifetime = items[0].text ?: "",
            reason = items[1].text ?: "",
        )
    }

    suspend fun register(taskId: String, spec: TaskSpec) {
        val ctx = currentCallContext()
        val earliest = if (spec.earliestMs != null) {
            Value.some(Value.Number(spec.earliestMs.toDouble()))
        } else {
            Value.none
        }
        val extra = Value.List(
            listOf(
                Value.Text(spec.kind.wire),
                Value.Text(spec.source),
                earliest,
                Value.Bool(spec.requiresNetwork),
                Value.Bool(spec.requiresPower),
            )
        )
        ctx.runtime.services.bgOp(ctx.callId, Abi.BG_REGISTER, taskId, extra)
    }

    suspend fun request(taskId: String, spec: RequestSpec = RequestSpec()) {
        val ctx = currentCallContext()
        val earliest = if (spec.earliestMs != null) {
            Value.some(Value.Number(spec.earliestMs.toDouble()))
        } else {
            Value.none
        }
        val extra = Value.List(
            listOf(
                earliest,
                Value.Bool(spec.requiresNetwork),
                Value.Bool(spec.requiresPower),
            )
        )
        ctx.runtime.services.bgOp(ctx.callId, Abi.BG_REQUEST, taskId, extra)
    }

    suspend fun unregister(taskId: String) {
        val ctx = currentCallContext()
        ctx.runtime.services.bgOp(ctx.callId, Abi.BG_UNREGISTER, taskId, Value.Unit)
    }
}
