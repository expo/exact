// Java runtime (JVM & Android ART) backing for `exact.app` (LLP 1279 D1, D4, D6).
package exact.app

import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.atomic.AtomicReference
import java.util.concurrent.locks.ReentrantLock
import kotlin.coroutines.coroutineContext

/**
 * Borrowed host handles lent only for the synchronous duration of [Platform.mainThread].
 * Do not store or retain any handle past the closure returning.
 */
class PlatformHandles internal constructor(
    val kind: PlatformKind,
    val rawApplication: Any?,
    val rawActivity: Any?,
    val classLoader: ClassLoader?,
) {
    /** Android `android.app.Application` instance (null on non-Android hosts). */
    val application: android.app.Application?
        get() = rawApplication as? android.app.Application

    /** Current Android `android.app.Activity` instance (null when headless or non-Android). */
    val activity: android.app.Activity?
        get() = rawActivity as? android.app.Activity
}

/** Runs native platform closures on the host's main/UI thread (LLP 1279 step 5c). */
object Platform {
    /**
     * Runs [body] on the host's main thread, lending [PlatformHandles] for its duration, and
     * returns its result.
     */
    suspend fun <R> mainThread(body: (PlatformHandles) -> R): R {
        val ctx = coroutineContext[CallContext]
            ?: throw ExactError("E_THREAD", "Platform.mainThread must run inside a source call")
        val resultRef = AtomicReference<Result<R>?>(null)
        ctx.runtime.platformMain(ctx.callId) { kindCode, appObj, actObj, loaderObj ->
            val handles = PlatformHandles(
                kind = PlatformKind.fromWire(kindCode),
                rawApplication = appObj,
                rawActivity = actObj,
                classLoader = loaderObj as? ClassLoader,
            )
            val outcome = try {
                Result.success(body(handles))
            } catch (t: Throwable) {
                Result.failure(
                    when (t) {
                        is ExactError -> t
                        else -> ExactError("E_PANIC", t.message ?: t.javaClass.simpleName)
                    }
                )
            }
            resultRef.set(outcome)
        }
        val outcome = resultRef.get()
            ?: throw ExactError("E_CANCELLED", "mainThread closure did not complete")
        return outcome.getOrThrow()
    }
}

/** Direct read-only little-endian ByteBuffer viewing Exact's memory in place. */
typealias RawBytes = ByteBuffer

val RawBytes.byteLength: Int get() = remaining()
fun RawBytes.getByte(at: Int): Byte = get(at)
fun RawBytes.getIntLE(at: Int): Int = getInt(at)
fun RawBytes.getDoubleLE(at: Int): Double = getDouble(at)

internal object PlatformLimits {
    const val enforceWasmByteLimit: Boolean = false
    const val maxBatchBytes: Int = Int.MAX_VALUE
    const val maxRecordsPerBatch: Int = 4_096
    const val maxKeepsPerTurn: Int = Int.MAX_VALUE
}

internal class PlatformLock {
    private val monitor = Any()
    inline fun <T> withLock(block: () -> T): T = synchronized(monitor, block)
}

internal class PlatformView(private val directBuffer: ByteBuffer?) {
    fun <T> readRange(handle: Long, start: Int, end: Int, block: (RawBytes) -> T): T {
        val length = end - start
        val slice = if (length == 0 || directBuffer == null) {
            EMPTY_DIRECT.asReadOnlyBuffer().order(ByteOrder.LITTLE_ENDIAN)
        } else {
            val dup = directBuffer.duplicate()
            dup.position(start)
            dup.limit(end)
            dup.slice().asReadOnlyBuffer().order(ByteOrder.LITTLE_ENDIAN)
        }
        return block(slice)
    }

    fun copyAll(handle: Long, length: Int): ByteArray? {
        if (length == 0) return ByteArray(0)
        val buf = directBuffer ?: return null
        if (buf.capacity() < length) return null
        val out = ByteArray(length)
        val dup = buf.duplicate()
        dup.position(0)
        dup.limit(length)
        dup.get(out)
        return out
    }

    companion object {
        private val EMPTY_DIRECT: ByteBuffer =
            ByteBuffer.allocateDirect(0).asReadOnlyBuffer().order(ByteOrder.LITTLE_ENDIAN)
    }
}

/** Wakes Exact from any thread. Safe to call after the library closes; Exact ignores old openings. */
class Waker internal constructor(
    private val wakeFnPtr: Long,
    private val hostContextPtr: Long,
    private val opening: Long,
) {
    fun wake() {
        JniBridge.wake(wakeFnPtr, hostContextPtr, opening)
    }
}

/** Returns a [Waker] for the active open library, callable from any thread. */
suspend fun waker(): Waker {
    val shared = currentCallContext().runtime.shared
    return Waker(shared.wakeFnPtr, shared.hostContextPtr, shared.opening)
}

/**
 * Runs [work] on a background thread tracked by this open library and returns its result on the
 * library's turn thread. [OpenSession.close] joins every thread started here.
 */
suspend fun <T> thread(work: () -> T): T {
    val ctx = currentCallContext()
    ctx.runtime.checkNotCancelled(ctx.callId)
    val waiter = Waiter<T>()
    val bg = Thread {
        val outcome = try {
            Result.success(work())
        } catch (t: Throwable) {
            Result.failure(
                when (t) {
                    is ExactError -> t
                    else -> ExactError("E_PANIC", t.message ?: t.javaClass.simpleName)
                }
            )
        }
        waiter.resolve(outcome)
    }
    bg.name = "exact-kotlin-worker"
    bg.isDaemon = true
    ctx.runtime.shared.registerThread(bg)
    try {
        bg.start()
    } catch (e: OutOfMemoryError) {
        ctx.runtime.shared.unregisterThread(bg)
        throw ExactError("E_THREAD", e.message ?: "could not start thread")
    }
    return ctx.runtime.awaitWaiter(ctx.callId, waiter)
}

/** Cross-thread state belonging to one open library (zero process-wide mutable state, P12). */
internal class SharedState(
    val wakeFnPtr: Long,
    val hostContextPtr: Long,
    val opening: Long,
) {
    private val lock = ReentrantLock()
    private val released = lock.newCondition()
    private val queue = ArrayList<() -> Unit>()
    private var turning = false
    private var closing = false
    private var closed = false
    private var turnThread: Thread? = null
    private val held = HashMap<Long, Int>()
    private val free = ArrayList<Long>()
    private val threads = ArrayList<Thread>()

    private inline fun <T> withLock(block: () -> T): T {
        lock.lock()
        try {
            return block()
        } finally {
            lock.unlock()
        }
    }

    fun wakeHost() {
        JniBridge.wake(wakeFnPtr, hostContextPtr, opening)
    }

    fun enqueue(task: () -> Unit) {
        val shouldWake = withLock {
            if (closed) return
            queue.add(task)
            if (closing) released.signalAll()
            !turning && !closing
        }
        if (shouldWake) wakeHost()
    }

    fun prependQueued(tasks: List<() -> Unit>) {
        if (tasks.isEmpty()) return
        withLock {
            if (!closed) queue.addAll(0, tasks)
        }
    }

    fun beginTurn() {
        withLock {
            turning = true
            turnThread = Thread.currentThread()
        }
    }

    fun isOnTurnThread(): Boolean {
        val current = Thread.currentThread()
        return withLock { (turning || closing) && turnThread === current }
    }

    fun takeQueued(): List<() -> Unit> = withLock {
        if (queue.isEmpty()) return emptyList()
        val batch = ArrayList(queue)
        queue.clear()
        batch
    }

    fun drainFree(limit: Int): List<Long> {
        if (limit <= 0) return emptyList()
        return withLock {
            if (free.isEmpty()) return emptyList()
            val take = minOf(free.size, limit)
            val result = ArrayList<Long>(take)
            for (i in 0 until take) result.add(free[i])
            free.subList(0, take).clear()
            result
        }
    }

    fun endTurn(): Boolean = withLock {
        turning = false
        turnThread = null
        queue.isNotEmpty() || free.isNotEmpty()
    }

    fun beginClosing() {
        withLock {
            closing = true
            turning = false
            turnThread = Thread.currentThread()
        }
    }

    fun markClosed() {
        withLock {
            closing = false
            closed = true
            turnThread = null
            queue.clear()
        }
    }

    fun addHolds(handle: Long, count: Int) {
        if (count <= 0) return
        withLock {
            held[handle] = (held[handle] ?: 0) + count
        }
    }

    fun releaseHold(handle: Long) {
        val shouldWake = withLock {
            val current = held[handle] ?: return
            val next = current - 1
            if (next == 0) {
                held.remove(handle)
                free.add(handle)
                released.signalAll()
                !turning && !closing && !closed
            } else {
                held[handle] = next
                return
            }
        }
        if (shouldWake) wakeHost()
    }

    fun waitForAllHoldsReleased(drain: (List<() -> Unit>) -> Unit) {
        while (true) {
            val batch = withLock {
                while (held.isNotEmpty() && queue.isEmpty()) {
                    released.awaitUninterruptibly()
                }
                if (held.isEmpty()) return
                val copy = ArrayList(queue)
                queue.clear()
                copy
            }
            drain(batch)
            Thread.yield()
        }
    }

    fun registerThread(thread: Thread) {
        withLock {
            threads.add(thread)
        }
    }

    fun unregisterThread(thread: Thread) {
        withLock {
            threads.remove(thread)
        }
    }

    fun reapFinishedThreads() {
        val finished = withLock {
            val done = ArrayList<Thread>()
            val it = threads.iterator()
            while (it.hasNext()) {
                val t = it.next()
                if (!t.isAlive) {
                    done.add(t)
                    it.remove()
                }
            }
            done
        }
        for (t in finished) {
            try {
                t.join()
            } catch (_: InterruptedException) {
            }
        }
    }

    fun joinAllThreads() {
        val all = withLock {
            val copy = ArrayList(threads)
            threads.clear()
            copy
        }
        for (t in all) {
            while (true) {
                try {
                    t.join()
                    break
                } catch (_: InterruptedException) {
                }
            }
        }
    }
}

/** Reads Exact's encoded event batch directly out of the JNI direct ByteBuffer without copying. */
private class DirectBufferReader(private val buf: ByteBuffer) : ByteReader() {
    private var pos = 0
    private val limit = buf.limit()

    init {
        buf.order(ByteOrder.LITTLE_ENDIAN)
    }

    override val remaining: Int get() = limit - pos

    override fun readByte(): Byte = buf.get(pos++)

    override fun readIntLE(): Int {
        val v = buf.getInt(pos)
        pos += 4
        return v
    }

    override fun readDoubleLE(): Double {
        val v = buf.getDouble(pos)
        pos += 8
        return v
    }

    override fun readUtf8(length: Int): String? {
        if (length == 0) return ""
        val bytes = ByteArray(length)
        val dup = buf.duplicate()
        dup.position(pos)
        dup.limit(pos + length)
        dup.get(bytes)
        pos += length
        return try {
            bytes.decodeToString(0, length, throwOnInvalidSequence = true)
        } catch (_: Exception) {
            null
        }
    }
}

/**
 * Per-opening JNI session object held by one global ref in `exact_kotlin_jni.c`.
 *
 * Packs work records and view bodies into a single reusable direct [ByteBuffer] so `turn` crosses
 * JNI once per turn with no extra callbacks.
 */
internal class JniSession internal constructor(private val session: OpenSession) {
    private var outBuf: ByteBuffer = ByteBuffer.allocateDirect(INITIAL_OUT_CAP)
        .order(ByteOrder.LITTLE_ENDIAN)

    /**
     * Runs one turn. Returns a direct [ByteBuffer] formatted as:
     * `[status: i32][recordsLen: i32][viewCount: i32][(viewLen: i32, viewFlags: i32) * viewCount][records bytes][view0 bytes ...]`
     */
    private fun turn(
        recordsBuf: ByteBuffer?,
        viewHandles: LongArray?,
        viewBuffers: Array<ByteBuffer?>?,
    ): ByteBuffer {
        val reader: ByteReader = if (recordsBuf == null || recordsBuf.limit() == 0) {
            ByteArrayReader(EMPTY_BYTES)
        } else {
            DirectBufferReader(recordsBuf)
        }
        val views: List<IncomingView> = if (viewHandles == null || viewHandles.isEmpty()) {
            emptyList()
        } else {
            val list = ArrayList<IncomingView>(viewHandles.size)
            for (i in viewHandles.indices) {
                val bb = viewBuffers?.get(i)
                val len = bb?.capacity() ?: 0
                list.add(IncomingView(viewHandles[i], len, PlatformView(bb)))
            }
            list
        }

        val status = session.turn(reader, views)
        if (status != 0) {
            val buf = outBuf
            buf.clear()
            buf.putInt(status)
            buf.putInt(0)
            buf.putInt(0)
            buf.flip()
            return buf
        }

        val rec = session.recordsScratch
        val outViews = session.viewsScratch
        val headerSize = 12L + outViews.size.toLong() * 8L
        var totalSizeLong = headerSize + rec.size.toLong()
        for (v in outViews) totalSizeLong += v.bytes.size.toLong()
        if (totalSizeLong > Int.MAX_VALUE.toLong()) {
            val buf = outBuf
            buf.clear()
            buf.putInt(1)
            buf.putInt(0)
            buf.putInt(0)
            buf.flip()
            return buf
        }
        val totalSize = totalSizeLong.toInt()

        if (outBuf.capacity() < totalSize) {
            var newCap = outBuf.capacity().coerceAtLeast(INITIAL_OUT_CAP)
            while (newCap < totalSize) {
                newCap = if (newCap < (1 shl 29)) newCap shl 1 else totalSize
            }
            outBuf = ByteBuffer.allocateDirect(newCap).order(ByteOrder.LITTLE_ENDIAN)
        }

        val buf = outBuf
        buf.clear()
        buf.putInt(0)
        buf.putInt(rec.size)
        buf.putInt(outViews.size)
        for (v in outViews) {
            buf.putInt(v.bytes.size)
            val flags = (if (v.ownedTable) 1 else 0) or (if (v.mainClosure) 2 else 0)
            buf.putInt(flags)
        }
        if (rec.size > 0) buf.put(rec.data, 0, rec.size)
        for (v in outViews) {
            if (v.bytes.isNotEmpty()) buf.put(v.bytes)
        }
        buf.flip()
        return buf
    }

    /** Shrinks an oversized output buffer after Exact has copied the work batch. */
    private fun release() {
        if (outBuf.capacity() > SHRINK_THRESHOLD) {
            outBuf = ByteBuffer.allocateDirect(INITIAL_OUT_CAP).order(ByteOrder.LITTLE_ENDIAN)
        }
    }

    private fun close() {
        session.close()
    }

    private fun invokeMainClosure(
        closureId: Long,
        platformKind: Int,
        application: Any?,
        activity: Any?,
        classLoader: Any?,
    ) {
        val fn = session.runtime.takeMainClosure(closureId) ?: return
        fn(platformKind, application, activity, classLoader)
    }

    private fun dropMainClosure(closureId: Long) {
        session.runtime.takeMainClosure(closureId)
    }

    companion object {
        private const val INITIAL_OUT_CAP = 65_536
        private const val SHRINK_THRESHOLD = 262_144
        private val EMPTY_BYTES = ByteArray(0)
    }
}

/** Static JNI entry points called by `exact_kotlin_jni.c`. Holds no mutable state (P12). */
internal object JniBridge {
    @JvmStatic
    private external fun nativeWake(wakeFnPtr: Long, hostContextPtr: Long, opening: Long)

    internal fun wake(wakeFnPtr: Long, hostContextPtr: Long, opening: Long) {
        nativeWake(wakeFnPtr, hostContextPtr, opening)
    }

    /**
     * Loads [appClassName] through [loader] (or `JniBridge`'s class loader when null) so
     * development reloads can supply a child-first DEX loader for edited `app.kt` classes.
     */
    @JvmStatic
    private fun openWithLoader(
        appClassName: String,
        loader: ClassLoader?,
        opening: Long,
        hostContextPtr: Long,
        wakeFnPtr: Long,
    ): JniSession {
        val resolved = loader ?: JniBridge::class.java.classLoader
        val appClass = Class.forName(appClassName, true, resolved)
        val ctor = appClass.getConstructor(Boolean::class.javaPrimitiveType)
        val shared = SharedState(wakeFnPtr, hostContextPtr, opening)
        val runtime = Runtime(shared)
        val session = OpenSession({ afterFailure -> ctor.newInstance(afterFailure) as App }, runtime)
        return JniSession(session)
    }
}
