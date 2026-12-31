// Shared test-only apps exercising dispatcher, batching, table, and codec rules across both
// the Java runtime and browser WebAssembly.
package exact.notes

import exact.app.App
import exact.app.Bytes
import exact.app.EveryStream
import exact.app.ExactError
import exact.app.ExactTestingApi
import exact.app.Files
import exact.app.Http
import exact.app.Life
import exact.app.Packages
import exact.app.RawTable
import exact.app.Secrets
import exact.app.Socket
import exact.app.Stream
import exact.app.StreamSampleWire
import exact.app.Task
import exact.app.Value
import exact.app.byteLength
import exact.app.fork
import exact.app.getByte
import exact.app.lastTurnJobCount
import exact.app.reopen
import exact.app.withTimeoutMs
import exact.app.yieldTurn
import kotlin.coroutines.Continuation
import kotlin.coroutines.resumeWithException
import kotlin.coroutines.suspendCoroutine

private const val WASM_MAX_WORK_BYTES = 16 shl 20
private const val OVER_16_MIB = 18 shl 20

internal class Careless(afterFailure: Boolean) : App {
    private var heldTable: RawTable? = null
    private var closeCheckTable: RawTable? = null
    private var lentOutcome: Result<Value>? = null
    private var borrower: Continuation<Value>? = null
    private var sharedToken: Task<String>? = null
    internal val platformState = CarelessPlatformState()
    private val rules = Rules()

    override fun close() {
        platformState.markClosing()
        val waiting = borrower
        if (waiting != null) {
            borrower = null
            waiting.resumeWithException(ExactError("E_CLOSED", "closed"))
        }
        val t = closeCheckTable
        if (t != null) {
            closeCheckTable = null
            val ok = try {
                t.read { it.byteLength }
                true
            } catch (_: Throwable) {
                false
            }
            carelessRecordReadAtClose(ok)
        }
    }

    override suspend fun call(source: String, args: List<Value>, tables: List<RawTable>): Value {
        return when (source) {
            "keep twice" -> {
                val t = tables[0]
                val one = fork { t.keep() }
                val two = fork { t.keep() }
                val k1 = one.await()
                val k2 = two.await()
                k1.close()
                // A premature release would free `t` before the HTTP reply returns in a later turn.
                try {
                    Http.get("https://notes.test/").send()
                } catch (_: ExactError) {
                }
                val sum = k2.use { kept ->
                    kept.read { bytes ->
                        var acc = 0
                        for (i in 0 until bytes.byteLength) acc += bytes.getByte(i).toInt() and 0xff
                        acc
                    }
                }
                Value.Number(sum.toDouble())
            }

            "keep and cancel" -> {
                val t = tables[0]
                val one = fork { t.keep() }
                val two = fork { t.keep() }
                // Let both children issue KEEP in this turn, then cancel `one` before EXACT_KEPT.
                yieldTurn()
                one.cancel()
                val k2 = two.await()
                try {
                    Http.get("https://notes.test/").send()
                } catch (_: ExactError) {
                }
                val sum = k2.use { kept ->
                    kept.read { bytes ->
                        var acc = 0
                        for (i in 0 until bytes.byteLength) acc += bytes.getByte(i).toInt() and 0xff
                        acc
                    }
                }
                Value.Number(sum.toDouble())
            }

            "send" -> {
                repeat(3) {
                    Http.get("https://notes.test/").send()
                }
                Value.Number(3.0)
            }

            "sign out" -> {
                reopen()
                Value.Number(0.0)
            }

            "spin" -> {
                while (true) {
                    yieldTurn()
                }
                @Suppress("UNREACHABLE_CODE")
                Value.Number(0.0)
            }

            "spin uncooperative" -> {
                while (true) {
                    try {
                        yieldTurn()
                    } catch (_: Throwable) {
                        // Deliberately ignore cancellation so `close` must enforce its turn bound.
                    }
                }
                @Suppress("UNREACHABLE_CODE")
                Value.Number(0.0)
            }

            "large" -> Value.Text("x".repeat(OVER_16_MIB))

            "large boundary" -> Value.Text("x".repeat(WASM_MAX_WORK_BYTES - 64 - 28 - 2))

            "large post" -> {
                val body = ByteArray(OVER_16_MIB) { 42 }
                try {
                    val reply = Http.post("https://notes.test/", body).send()
                    Value.Number(reply.status.toDouble())
                } catch (_: ExactError) {
                    Value.Number(1.0)
                }
            }

            "large post boundary" -> {
                val body = ByteArray(WASM_MAX_WORK_BYTES - 64 - 80 - 2)
                try {
                    Http.post("https://notes.test/", body).send()
                    Value.Number(0.0)
                } catch (_: ExactError) {
                    Value.Number(1.0)
                }
            }

            "keep large" -> {
                tables[0].keep().use { kept ->
                    Http.get("https://notes.test/").send()
                    Value.Number(kept.length.toDouble())
                }
            }

            "deep" -> {
                val depth = args.firstOrNull()?.number?.toInt() ?: 100
                var v: Value = Value.Unit
                repeat(depth) { v = Value.some(v) }
                v
            }

            "shared deferred" -> {
                val shared = fork {
                    Http.get("https://notes.test/").send().body.decodeToString()
                }
                val first = fork { shared.await() }
                val second = fork { shared.await() }
                Value.Text("${first.await()}:${second.await()}")
            }

            "shared token" -> {
                val d = sharedToken ?: fork {
                    Http.get("https://notes.test/").send().body.decodeToString()
                }.also { sharedToken = it }
                Value.Text(d.await())
            }

            "orphan spin" -> {
                fork {
                    while (true) {
                        yieldTurn()
                    }
                }
                Value.Number(1.0)
            }

            "orphan grandchild spin" -> {
                fork {
                    fork {
                        while (true) {
                            yieldTurn()
                        }
                    }
                    1
                }.await()
                Value.Number(2.0)
            }

            "orphan keep on error" -> {
                val a = fork { Http.get("https://notes.test/").send() }
                @Suppress("UNUSED_VARIABLE")
                val b = fork { tables[0].keep() }
                a.await()
                Value.Unit
            }

            "deep async" -> {
                val depth = args.firstOrNull()?.number?.toInt() ?: 15_000
                diveAsync(depth)
            }

            "crash" -> throw RuntimeException("the test asked for it")

            "noop" -> Value.Unit

            "keep and wait" -> {
                tables[0].keep().use { kept ->
                    Http.get("https://notes.test/").send()
                    Value.Number(kept.length.toDouble())
                }
            }

            "lend" -> {
                val outcome = try {
                    Http.get("https://notes.test/").send()
                    Result.success<Value>(Value.Unit)
                } catch (e: Throwable) {
                    Result.failure<Value>(e)
                }
                val waiting = borrower
                if (waiting != null) {
                    borrower = null
                    waiting.resumeWith(outcome)
                } else {
                    lentOutcome = outcome
                }
                Value.Unit
            }

            "borrow" -> {
                val existing = lentOutcome
                if (existing != null) {
                    lentOutcome = null
                    existing.getOrThrow()
                } else {
                    suspendCoroutine { cont ->
                        borrower = cont
                    }
                }
            }

            "flood" -> {
                val count = args.firstOrNull()?.number?.toInt() ?: 10_000
                val reqs = List(count) { fork { Http.get("https://notes.test/").send() } }
                for (r in reqs) r.await()
                Value.Number(0.0)
            }

            "burst" -> {
                val reqs = List(5) { fork { Http.get("https://notes.test/").send() } }
                for (r in reqs) r.await()
                Value.Number(5.0)
            }

            "hold" -> {
                heldTable = tables[0]
                val len = tables[0].read { it.byteLength }
                Value.Number(len.toDouble())
            }

            "hold for close" -> {
                closeCheckTable = tables[0]
                val len = tables[0].read { it.byteLength }
                Value.Number(len.toDouble())
            }

            "read stale" -> {
                val t = heldTable ?: throw ExactError.code("E_MISSING", "no table held")
                Value.Number(t.read { it.byteLength }.toDouble())
            }

            "keep stale" -> {
                val t = heldTable ?: throw ExactError.code("E_MISSING", "no table held")
                t.keep().close()
                Value.Number(0.0)
            }

            "read range" -> {
                val start = args[0].number!!.toInt()
                val end = args[1].number!!.toInt()
                val sum = tables[0].readRange(start, end) { bytes ->
                    var acc = 0
                    for (i in 0 until bytes.byteLength) acc += bytes.getByte(i).toInt() and 0xff
                    acc
                }
                Value.Number(sum.toDouble())
            }

            "kept range" -> {
                val start = args[0].number!!.toInt()
                val end = args[1].number!!.toInt()
                val sum = tables[0].keep().use { kept ->
                    kept.readRange(start, end) { bytes ->
                        var acc = 0
                        for (i in 0 until bytes.byteLength) acc += bytes.getByte(i).toInt() and 0xff
                        acc
                    }
                }
                Value.Number(sum.toDouble())
            }

            "svc begin task" -> {
                val task = Life.beginBackgroundTask("save")
                task.end()
                Value.Number((task.remainingMs ?: 0L).toDouble())
            }

            "svc open picked" -> {
                val handle = Files.openPicked("tok-1")
                handle.close()
                Value.Unit
            }

            "svc watch first" -> {
                val watcher = Files.watch("/tmp/watch-dir")
                try {
                    val ev = watcher.next()
                    Value.Text(if (ev != null) "${ev.kind.name.lowercase()}:${ev.path}" else "closed")
                } finally {
                    watcher.close()
                }
            }

            "svc with timeout fast" -> {
                val v = withTimeoutMs(60_000L) {
                    Http.get("https://notes.test/").send()
                    7
                }
                Value.Number(v.toDouble())
            }

            "svc secrets get" -> {
                Secrets.read("k")
                Value.Unit
            }

            "5bc ping" -> Value.Text("pong")

            "5bc ws roundtrip" -> {
                val sock = Socket.connect("wss://chat.test/live")
                    .header("X-Client", "kotlin")
                    .protocol("chat.v1")
                    .open()
                val (tx, rx) = sock.split()
                tx.sendText("hi-ws")
                tx.sendBinary(byteArrayOf(1, 2, 3))
                val m1 = (rx.recv() as? Socket.Message.Text)?.text ?: ""
                val m2 = (rx.recv() as? Socket.Message.Text)?.text ?: ""
                tx.flush()
                val closed = tx.close(4001, "bye")
                Value.Text("${sock.protocol}:${sock.header("X-Server") ?: ""}:$m1,$m2:${closed.code}:${closed.reason}")
            }

            "5bc http stream upload" -> {
                val (sender, stream) = Http.bodyChannel()
                var progressCount = 0
                val feeder = fork {
                    sender.send("part1-")
                    sender.send("part2")
                    sender.close()
                }
                val reply = Http.post("https://upload.test/data")
                    .bodyStream(stream)
                    .onProgress { progressCount++ }
                    .open()
                val text = reply.use { it.text() }
                feeder.await()
                Value.Text("${reply.status}:${reply.header("X-Mode") ?: ""}:$text:$progressCount")
            }

            "5bc http save file" -> {
                val saved = Http.get("https://files.test/a").saveToFile("out.bin")
                Value.Text("${saved.status}:${saved.bytesWritten}")
            }

            "5bc transfer" -> {
                val events = Http.transferEvents()
                val info = Http.backgroundDownload("t-1", "https://api.test/f", "f.bin").start()
                val ev = events.use { it.next() }
                val status = (ev as? Http.TransferEvent.Completed)?.status ?: 0
                Value.Text("${info.id}:$status")
            }

            "5bc packages" -> {
                val reply = Packages.call("@exact/device", "getInfo", Value.List(emptyList()))
                val sub = Packages.subscribe("@exact/device", "network", Value.List(emptyList())) { v, _ ->
                    v.text
                }
                val ev = sub.use { it.next() ?: "" }
                Value.Text("${reply.value.text ?: ""}:${reply.views.size}:$ev")
            }

            "5bc stream bytes" -> {
                val out = Stream.openForCurrentCall<Bytes> { b ->
                    StreamSampleWire.OwnedView(b.toByteArray(), isBytes = true)
                }
                out.push(Bytes("zero-copy-bytes"))
                out.close()
                Value.StreamDone
            }

            else -> if (source.startsWith("rules ")) {
                rules.call(source)
            } else {
                carelessPlatformCall(platformState, source, args, tables)
            }
        }
    }

    private suspend fun diveAsync(depth: Int): Value {
        if (depth <= 0) {
            Http.get("https://notes.test/").send()
            return Value.Unit
        }
        return fork { diveAsync(depth - 1) }.await()
    }
}

internal class Waiting(afterFailure: Boolean) : App {
    @OptIn(ExactTestingApi::class)
    override suspend fun call(source: String, args: List<Value>, tables: List<RawTable>): Value {
        if (source == "jobs") {
            return Value.Number(lastTurnJobCount().toDouble())
        }
        Http.get("https://notes.test/").send()
        return Value.Unit
    }
}
