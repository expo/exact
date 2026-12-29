// Browser WebAssembly helpers and `@WasmExport` entry points for Notes.
@file:OptIn(
    kotlin.wasm.ExperimentalWasmInterop::class,
    kotlin.wasm.unsafe.UnsafeWasmMemoryApi::class,
)
package exact.notes

import exact.app.Kept
import exact.app.WasmLibrary
import kotlin.wasm.WasmExport
import kotlin.wasm.unsafe.Pointer

internal class NotesPlatformState {
    private var reading = false

    fun markClosing() {}
    fun markReading() {
        reading = true
    }
    fun isReading(): Boolean = reading
}

/** Reads the kept table in the turn on WebAssembly, where threads are native-only. */
internal suspend fun runSum(state: NotesPlatformState, rounds: Int, table: Kept): Double {
    return table.use { kept ->
        val total = kept.read { bestOf(it).total }
        state.markReading()
        total
    }
}

private val notesLib = WasmLibrary(
    exportsBytes = notesExports(),
    functionCount = 1,
    makeApp = { afterFailure -> Notes(afterFailure) },
)

@WasmExport("exact_library")
fun exactLibrary(): Int = notesLib.library()

@WasmExport("exact_reserve")
fun exactReserve(length: Int): Int = notesLib.reserve(length)

@WasmExport("exact_open")
fun exactOpen(hostPtr: Int): Int = notesLib.open(hostPtr)

@WasmExport("exact_turn")
fun exactTurn(app: Int, eventsPtr: Int, workPtr: Int): Int = notesLib.turn(app, eventsPtr, workPtr)

@WasmExport("exact_release")
fun exactRelease(app: Int) = notesLib.release(app)

@WasmExport("exact_close")
fun exactClose(app: Int) = notesLib.close(app)

/** Direct function `best`: scans the IBSL slab directly in linear memory with no ByteArray copy. */
@WasmExport("exact_function_best")
fun exactFunctionBest(viewPtr: Int, outPtr: Int): Int {
    if (viewPtr == 0 || outPtr == 0) return 1
    val vp = Pointer(viewPtr.toUInt())
    val dataAddr = (vp + 8).loadInt()
    val len = (vp + 12).loadInt()
    if (dataAddr == 0 || len < 44) return 1

    val base = Pointer(dataAddr.toUInt())
    val count = (base + 24).loadInt()
    val stride = (base + 28).loadInt()
    val rowsOffset = (base + 40).loadInt()
    var total = 0.0
    var active = 0
    var bestRow = 0
    if (count > 0) {
        if (stride < 20 || rowsOffset < 0) return 1
        val lastEnd = rowsOffset.toLong() + (count - 1).toLong() * stride.toLong() + 20L
        if (lastEnd > len.toLong()) return 1
        var most = Double.NEGATIVE_INFINITY
        var rowPtr = base + rowsOffset
        for (row in 0 until count) {
            if ((rowPtr + 16).loadInt() != 0) {
                val price = Double.fromBits(rowPtr.loadLong())
                val qty = Double.fromBits((rowPtr + 8).loadLong())
                val value = price * qty
                total += value
                active++
                if (value > most) {
                    most = value
                    bestRow = row
                }
            }
            rowPtr += stride
        }
    }
    val out = Pointer(outPtr.toUInt())
    out.storeLong(total.toRawBits())
    (out + 8).storeInt(active)
    (out + 12).storeInt(bestRow)
    return 0
}
