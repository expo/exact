// JVM-only Careless platform calls, test probes, codec roundtrip, and fault-recovery tests.
package exact.notes

import exact.app.ExactError
import exact.app.Http
import exact.app.Table
import exact.app.Value
import exact.app.async
import exact.app.byteLength
import exact.app.thread
import exact.app.yield
import java.util.concurrent.atomic.AtomicInteger
import kotlin.coroutines.resume
import kotlin.coroutines.suspendCoroutine

internal fun carelessRecordReadAtClose(ok: Boolean) {
    TestProbes.setReadAtClose(ok)
}

internal fun waitingRecordResume() {
    TestProbes.recordResume()
}

internal suspend fun carelessPlatformCall(
    source: String,
    args: List<Value>,
    tables: List<Table>,
): Value {
    return when (source) {
        "direct buffer checks" -> {
            val t = tables[0]
            val props = t.read { buf ->
                val rangeOk = t.readRange(10, 26) { sub ->
                    sub.isDirect && sub.isReadOnly && sub.remaining() == 16 && sub.get(0) == buf.get(10)
                }
                listOf(Value.Bool(buf.isDirect), Value.Bool(buf.isReadOnly), Value.Bool(rangeOk))
            }
            Value.Record(props)
        }

        "read on thread" -> {
            val t = tables[0]
            val failed = thread {
                try {
                    t.read { it.byteLength }
                    false
                } catch (e: ExactError) {
                    e.code == "E_TABLE"
                }
            }
            Value.Bool(failed)
        }

        "thread checks" -> {
            val entryThread = Thread.currentThread()
            val helperThread = suspendHelper()
            yield()
            val afterYieldThread = Thread.currentThread()
            val childThread = async { Thread.currentThread() }.await()
            Http.get("https://notes.test/").send()
            val afterHttpThread = Thread.currentThread()
            val workerThread = thread { Thread.currentThread() }
            val afterWorkerThread = Thread.currentThread()
            // Raw foreign Thread resuming a `suspendCoroutine` continuation must wake Exact and
            // resume on Exact's turn thread through `LibraryDispatcher`.
            var foreignThread: Thread? = null
            val fromForeign = suspendCoroutine<Boolean> { cont ->
                val t = Thread {
                    foreignThread = Thread.currentThread()
                    cont.resume(true)
                }
                t.isDaemon = true
                t.start()
            }
            val afterForeignThread = Thread.currentThread()
            Value.Record(
                listOf(
                    Value.Bool(helperThread === entryThread),
                    Value.Bool(afterYieldThread === entryThread),
                    Value.Bool(childThread === entryThread),
                    Value.Bool(afterHttpThread === entryThread),
                    Value.Bool(workerThread !== entryThread),
                    Value.Bool(afterWorkerThread === entryThread),
                    Value.Bool(fromForeign && foreignThread !== entryThread),
                    Value.Bool(afterForeignThread === entryThread),
                )
            )
        }

        "throw npe" -> {
            val x: String? = null
            @Suppress("UNNECESSARY_NOT_NULL_ASSERTION")
            Value.Number(x!!.length.toDouble())
        }

        "throw soe" -> {
            Value.Number(recurseForever(0).toDouble())
        }

        else -> throw ExactError.code("E_ARGUMENTS", source)
    }
}

private suspend fun suspendHelper(): Thread = Thread.currentThread()

private fun recurseForever(n: Int): Int {
    val next = if (n < 0) 0 else recurseForever(n + 1)
    return next + 1
}

/** Static probes called from `exact_kotlin_jni.c` in tests only. Not part of `exact.app`. */
object TestProbes {
    private val readAtClose = AtomicInteger(-1)
    private val resumes = AtomicInteger(0)

    internal fun setReadAtClose(ok: Boolean) {
        readAtClose.set(if (ok) 1 else 0)
    }

    @JvmStatic
    fun takeReadAtClose(): Int = readAtClose.getAndSet(-1)

    @JvmStatic
    fun resetResumes() {
        resumes.set(0)
    }

    internal fun recordResume() {
        resumes.incrementAndGet()
    }

    @JvmStatic
    fun loadResumes(): Int = resumes.get()

    @JvmStatic
    fun valueRoundtrip(input: ByteArray): ByteArray? {
        val decoded = Value.decode(input) ?: return null
        return decoded.encoded()
    }

    @JvmStatic
    fun valueEncodeSample(): ByteArray {
        val sample = Value.Record(
            listOf(
                Value.Number(-1.5),
                Value.Bool(true),
                Value.Text("héllo"),
                Value.Unit,
                Value.none,
                Value.some(Value.List(listOf(Value.Text(""), Value.Number(9e15)))),
            )
        )
        return sample.encoded()
    }

    /**
     * Exercises both cold and JIT-compiled `NullPointerException` (implicit null check SIGSEGV
     * on HotSpot) and `StackOverflowError` (stack guard-page SIGSEGV on HotSpot), returning 0 if
     * all four recover cleanly.
     */
    @JvmStatic
    fun recoverFaults(warmupIterations: Int): Int {
        // 1. Cold NullPointerException.
        var caughtColdNpe = false
        try {
            derefLength(null)
        } catch (_: NullPointerException) {
            caughtColdNpe = true
        }
        if (!caughtColdNpe) return 1

        // 2. Warm `derefLength` so C1/C2 compiles an implicit null check (hardware SIGSEGV trap),
        // then trigger NullPointerException again.
        var sink = 0
        for (i in 0 until warmupIterations) {
            sink += derefLength("exact")
        }
        if (sink == 0 && warmupIterations > 0) return 2
        var caughtHotNpe = false
        try {
            derefLength(null)
        } catch (_: NullPointerException) {
            caughtHotNpe = true
        }
        if (!caughtHotNpe) return 3

        // 3. Cold StackOverflowError.
        var caughtColdSoe = false
        try {
            sink += recurseForever(0)
        } catch (_: StackOverflowError) {
            caughtColdSoe = true
        }
        if (!caughtColdSoe) return 4

        // 4. Repeat StackOverflowError to verify HotSpot re-guards the stack yellow/red zones.
        var caughtSecondSoe = false
        try {
            sink += recurseForever(0)
        } catch (_: StackOverflowError) {
            caughtSecondSoe = true
        }
        if (!caughtSecondSoe) return 5

        return 0
    }

    private fun derefLength(s: String?): Int = s!!.length
}
