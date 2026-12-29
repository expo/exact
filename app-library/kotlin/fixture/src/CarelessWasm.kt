// Browser WebAssembly entry points for Careless & Waiting test libraries.
@file:OptIn(kotlin.wasm.ExperimentalWasmInterop::class)
package exact.notes

import exact.app.ExactError
import exact.app.Table
import exact.app.Value
import exact.app.WasmLibrary
import kotlin.wasm.WasmExport

private var wasmReadAtClose: Int = -1
private var wasmResumes: Int = 0

internal fun carelessRecordReadAtClose(ok: Boolean) {
    wasmReadAtClose = if (ok) 1 else 0
}

internal fun waitingRecordResume() {
    wasmResumes++
}

internal class CarelessPlatformState {
    fun markClosing() {}
}

internal suspend fun carelessPlatformCall(
    state: CarelessPlatformState,
    source: String,
    args: List<Value>,
    tables: List<Table>,
): Value {
    return when (source) {
        "wait" -> {
            exact.app.Http.get("https://notes.test/").send()
            waitingRecordResume()
            Value.Unit
        }
        "polls" -> {
            val v = wasmResumes
            wasmResumes = 0
            Value.Number(v.toDouble())
        }
        "read late" -> {
            val t = tables[0]
            exact.app.Http.get("https://notes.test/").send()
            Value.Number(t.read { it.size }.toDouble())
        }
        "read at close" -> Value.Number(wasmReadAtClose.toDouble())
        else -> throw ExactError.code("E_ARGUMENTS", source)
    }
}

private val carelessLib = WasmLibrary(
    exportsBytes = Value.List(emptyList()).encoded(),
    functionCount = 0,
    makeApp = { afterFailure -> Careless(afterFailure) },
)

@WasmExport("exact_library")
fun exactLibrary(): Int = carelessLib.library()

@WasmExport("exact_reserve")
fun exactReserve(length: Int): Int = carelessLib.reserve(length)

@WasmExport("exact_open")
fun exactOpen(hostPtr: Int): Int = carelessLib.open(hostPtr)

@WasmExport("exact_turn")
fun exactTurn(app: Int, eventsPtr: Int, workPtr: Int): Int =
    carelessLib.turn(app, eventsPtr, workPtr)

@WasmExport("exact_release")
fun exactRelease(app: Int) = carelessLib.release(app)

@WasmExport("exact_close")
fun exactClose(app: Int) = carelessLib.close(app)
