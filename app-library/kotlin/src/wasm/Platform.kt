// Browser WebAssembly backing for `exact.app` (LLP 1279 D2, D4, D6).
//
// Uses Kotlin/Wasm linear memory (`Pointer`) for zero-extra-JS-glue ABI marshaling so a single
// thin adapter meets `app-library/web/carrier.mjs` unchanged.
@file:OptIn(
    kotlin.wasm.ExperimentalWasmInterop::class,
    kotlin.wasm.unsafe.UnsafeWasmMemoryApi::class,
)
package exact.app

import kotlin.wasm.WasmImport
import kotlin.wasm.unsafe.Pointer

class PlatformHandles internal constructor(val kind: PlatformKind)

object Platform {
    suspend fun <R> mainThread(body: (PlatformHandles) -> R): R {
        @Suppress("UNUSED_EXPRESSION")
        body
        throw ExactError(
            "E_UNSUPPORTED",
            "A web page has no native window, activity, or view controller handles; " +
                "use browser APIs or device packages instead.",
        )
    }
}

typealias RawBytes = ByteArray

val RawBytes.byteLength: Int get() = size
fun RawBytes.getByte(at: Int): Byte = this[at]
fun RawBytes.getIntLE(at: Int): Int =
    (this[at].toInt() and 0xff) or
        ((this[at + 1].toInt() and 0xff) shl 8) or
        ((this[at + 2].toInt() and 0xff) shl 16) or
        ((this[at + 3].toInt() and 0xff) shl 24)

fun RawBytes.getDoubleLE(at: Int): Double {
    val lo = (this[at].toLong() and 0xffL) or
        ((this[at + 1].toLong() and 0xffL) shl 8) or
        ((this[at + 2].toLong() and 0xffL) shl 16) or
        ((this[at + 3].toLong() and 0xffL) shl 24)
    val hi = (this[at + 4].toLong() and 0xffL) or
        ((this[at + 5].toLong() and 0xffL) shl 8) or
        ((this[at + 6].toLong() and 0xffL) shl 16) or
        ((this[at + 7].toLong() and 0xffL) shl 24)
    return Double.fromBits(lo or (hi shl 32))
}

@WasmImport("./exact-host.mjs", "wake")
internal external fun hostWake(opening: Long)

@WasmImport("./exact-host.mjs", "read")
internal external fun hostRead(handle: Long, from: Int, length: Int, into: Int): Int

@WasmImport("./exact-host.mjs", "grow")
internal external fun hostGrow(minBytes: Int): Int

internal object PlatformLimits {
    const val enforceWasmByteLimit: Boolean = true
    val maxBatchBytes: Int get() = Abi.WASM_LIMIT_BYTES
    val maxRecordsPerBatch: Int get() = Abi.WASM_LIMIT_RECORDS - 1
    val maxKeepsPerTurn: Int get() = Abi.WASM_LIMIT_RECORDS / 2
}

/** Single-threaded no-op lock on WebAssembly. */
internal class PlatformLock {
    inline fun <T> withLock(block: () -> T): T = block()
}

internal class PlatformView {
    fun <T> readRange(handle: Long, start: Int, end: Int, block: (RawBytes) -> T): T {
        val length = end - start
        if (length == 0) return block(EMPTY_BYTES)
        val bytes = readFromHost(handle, start, length)
            ?: throw IllegalStateException("Exact refused to read table handle $handle")
        return block(bytes)
    }

    fun copyAll(handle: Long, length: Int): ByteArray? {
        if (length == 0) return EMPTY_BYTES
        return readFromHost(handle, 0, length)
    }

    companion object {
        private val EMPTY_BYTES = ByteArray(0)
    }
}

/** Single-threaded state owned by one open library inside one WebAssembly instance. */
internal class SharedState(val opening: Long) {
    private val queue = ArrayList<() -> Unit>()
    private var turning = false
    private var closing = false
    private var closed = false
    private val held = HashMap<Long, Int>()
    private val free = ArrayList<Long>()

    fun wakeHost() {
        hostWake(opening)
    }

    fun enqueue(task: () -> Unit) {
        if (closed) return
        queue.add(task)
        if (!turning && !closing) wakeHost()
    }

    fun prependQueued(tasks: List<() -> Unit>) {
        if (tasks.isEmpty() || closed) return
        queue.addAll(0, tasks)
    }

    fun beginTurn() {
        turning = true
    }

    fun isOnTurnThread(): Boolean = turning || closing

    fun takeQueued(): List<() -> Unit> {
        if (queue.isEmpty()) return emptyList()
        val batch = ArrayList(queue)
        queue.clear()
        return batch
    }

    fun drainFree(limit: Int): List<Long> {
        if (limit <= 0 || free.isEmpty()) return emptyList()
        val take = minOf(free.size, limit)
        val result = ArrayList<Long>(take)
        for (i in 0 until take) result.add(free[i])
        free.subList(0, take).clear()
        return result
    }

    fun endTurn(): Boolean {
        turning = false
        return queue.isNotEmpty() || free.isNotEmpty()
    }

    fun beginClosing() {
        closing = true
        turning = false
    }

    fun markClosed() {
        closing = false
        closed = true
        queue.clear()
    }

    fun addHolds(handle: Long, count: Int) {
        if (count <= 0) return
        held[handle] = (held[handle] ?: 0) + count
    }

    fun releaseHold(handle: Long) {
        val current = held[handle] ?: return
        val next = current - 1
        if (next == 0) {
            held.remove(handle)
            free.add(handle)
            if (!turning && !closing && !closed) wakeHost()
        } else {
            held[handle] = next
        }
    }

    fun reapFinishedThreads() {}
    fun joinAllThreads() {}
    fun waitForAllHoldsReleased(drain: (List<() -> Unit>) -> Unit) {}
}

/**
 * Linear memory layout for one isolated Kotlin/Wasm instance:
 * - `[64..reserveBase)`: static `exact_library` table + encoded exports bytes (up to `EXACT_BYTES`)
 * - `[reserveBase..reserveEnd)`: host-reserved buffer returned by `exact_reserve`
 * - `[reserveEnd..)`: transient scratch for `exact.read` during a turn, or output work batch
 *   returned by `exact_turn` (non-overlapping with `exact_reserve` because Exact reads `work`
 *   after `exact_turn` and before `exact_release`)
 *
 * Each `WebAssembly.Instance` gets its own `WebAssembly.Memory`, so sessions share nothing (P12).
 */
internal object WasmArena {
    const val TABLE_ADDR = 64
    const val EXPORTS_ADDR = 128
    private const val MIN_RESERVE_BASE = 4096

    private var reserveBase: Int = MIN_RESERVE_BASE
    var reserveEnd: Int = MIN_RESERVE_BASE
        private set

    fun align8(n: Int): Int = (n + 7) and 7.inv()

    fun initExports(exportsSize: Int): Boolean {
        if (exportsSize < 0 || exportsSize > Abi.WASM_LIMIT_BYTES) return false
        val base = align8(EXPORTS_ADDR + exportsSize).coerceAtLeast(MIN_RESERVE_BASE)
        if (base < EXPORTS_ADDR || hostGrow(base) == 0) return false
        reserveBase = base
        reserveEnd = base
        return true
    }

    fun reserve(length: Int): Int {
        if (length < 0) return 0
        val aligned = align8(length.coerceAtLeast(8))
        val end = reserveBase + aligned
        if (end < reserveBase || hostGrow(end) == 0) return 0
        reserveEnd = end
        return reserveBase
    }

    fun allocScratch(length: Int): Int {
        val base = align8(reserveEnd)
        val end = base + align8(length.coerceAtLeast(8))
        if (end < base || hostGrow(end) == 0) return 0
        return base
    }
}

internal fun readFromHost(handle: Long, start: Int, length: Int): ByteArray? {
    val ptr = WasmArena.allocScratch(length)
    if (ptr == 0) return null
    val status = hostRead(handle, start, length, ptr)
    if (status != 0) return null
    return readLinearBytes(ptr, length)
}

internal fun readLinearBytes(addr: Int, length: Int): ByteArray {
    val out = ByteArray(length)
    var p = Pointer(addr.toUInt())
    for (i in 0 until length) {
        out[i] = p.loadByte()
        p += 1
    }
    return out
}

internal fun writeLinearBytes(addr: Int, src: ByteArray, length: Int = src.size) {
    var p = Pointer(addr.toUInt())
    for (i in 0 until length) {
        p.storeByte(src[i])
        p += 1
    }
}

/** Reads an event batch directly out of linear memory without copying it into a ByteArray first. */
private class LinearMemoryReader(baseAddr: Int, private val length: Int) : ByteReader() {
    private var offset = 0
    private val base = baseAddr

    override val remaining: Int get() = length - offset

    override fun readByte(): Byte {
        val b = Pointer((base + offset).toUInt()).loadByte()
        offset += 1
        return b
    }

    override fun readIntLE(): Int {
        val v = Pointer((base + offset).toUInt()).loadInt()
        offset += 4
        return v
    }

    override fun readDoubleLE(): Double {
        val bits = Pointer((base + offset).toUInt()).loadLong()
        offset += 8
        return Double.fromBits(bits)
    }

    override fun readUtf8(length: Int): String? {
        if (length == 0) return ""
        val bytes = readLinearBytes(base + offset, length)
        offset += length
        return try {
            bytes.decodeToString(0, length, throwOnInvalidSequence = true)
        } catch (_: Exception) {
            null
        }
    }
}

/** Bridges `@WasmExport` ABI entry points to one [OpenSession] per WebAssembly instance. */
class WasmLibrary(
    private val exportsBytes: ByteArray,
    private val functionCount: Int,
    private val makeApp: (Boolean) -> App,
) {
    private var tableWritten = false
    private val sessions = HashMap<Int, OpenSession>()
    private var nextHandle = 1

    fun library(): Int {
        if (!tableWritten) {
            if (!WasmArena.initExports(exportsBytes.size)) return 0
            writeLinearBytes(WasmArena.EXPORTS_ADDR, exportsBytes)
            val t = Pointer(WasmArena.TABLE_ADDR.toUInt())
            t.storeInt(Abi.VERSION)
            (t + 4).storeInt(44) // sizeof(exact_library) on wasm32
            (t + 8).storeInt(WasmArena.EXPORTS_ADDR)
            (t + 12).storeInt(exportsBytes.size)
            (t + 16).storeInt(0) // functions pointer unused on wasm32 (resolved by export name)
            (t + 20).storeInt(functionCount)
            (t + 24).storeInt(0)
            (t + 28).storeInt(0)
            (t + 32).storeInt(0)
            (t + 36).storeInt(0)
            (t + 40).storeInt(0) // drop_view unused on wasm32
            tableWritten = true
        }
        return WasmArena.TABLE_ADDR
    }

    fun reserve(length: Int): Int = WasmArena.reserve(length)

    fun open(hostPtr: Int): Int {
        if (hostPtr == 0) return 0
        val opening = Pointer(hostPtr.toUInt()).loadLong()
        val shared = SharedState(opening)
        val runtime = Runtime(shared)
        val session = OpenSession(makeApp, runtime)
        val handle = nextHandle++
        sessions[handle] = session
        return handle
    }

    fun turn(appHandle: Int, eventsPtr: Int, workPtr: Int): Int {
        val session = sessions[appHandle] ?: return 2
        val ep = Pointer(eventsPtr.toUInt())
        val recPtr = ep.loadInt()
        val recLen = (ep + 4).loadInt()
        val viewsPtr = (ep + 8).loadInt()
        val viewCount = (ep + 12).loadInt()

        val reader: ByteReader = if (recLen == 0) {
            ByteArrayReader(ByteArray(0))
        } else {
            LinearMemoryReader(recPtr, recLen)
        }
        val views = if (viewCount == 0) {
            emptyList()
        } else {
            val list = ArrayList<IncomingView>(viewCount)
            for (i in 0 until viewCount) {
                val vp = Pointer((viewsPtr + i * 16).toUInt())
                val handle = vp.loadLong()
                val length = (vp + 12).loadInt()
                list.add(IncomingView(handle, length, PlatformView()))
            }
            list
        }

        val status = session.turn(reader, views)
        if (status != 0) return status

        val rec = session.recordsScratch
        val outViews = session.viewsScratch
        val viewsBytes = outViews.size * 16
        val recAligned = WasmArena.align8(rec.size)
        var total = viewsBytes + recAligned
        for (v in outViews) total += WasmArena.align8(v.bytes.size)

        val base = WasmArena.allocScratch(total)
        if (base == 0) return 1

        val outViewsAddr = base
        val outRecAddr = base + viewsBytes
        writeLinearBytes(outRecAddr, rec.data, rec.size)

        var bodyAddr = outRecAddr + recAligned
        for (i in outViews.indices) {
            val body = outViews[i].bytes
            val vp = Pointer((outViewsAddr + i * 16).toUInt())
            vp.storeLong(0L)
            if (body.isNotEmpty()) {
                writeLinearBytes(bodyAddr, body)
                (vp + 8).storeInt(bodyAddr)
                (vp + 12).storeInt(body.size)
                bodyAddr += WasmArena.align8(body.size)
            } else {
                (vp + 8).storeInt(0)
                (vp + 12).storeInt(0)
            }
        }

        val wp = Pointer(workPtr.toUInt())
        wp.storeInt(if (rec.size > 0) outRecAddr else 0)
        (wp + 4).storeInt(rec.size)
        (wp + 8).storeInt(if (outViews.isNotEmpty()) outViewsAddr else 0)
        (wp + 12).storeInt(outViews.size)
        return 0
    }

    fun release(appHandle: Int) {
        // Work output sits in `WasmArena` and is overwritten on the next turn.
    }

    fun close(appHandle: Int) {
        val session = sessions.remove(appHandle) ?: return
        session.close()
    }
}
