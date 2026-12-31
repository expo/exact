package exact.android

import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.content.ComponentName
import android.content.Context
import android.os.Build
import android.os.PersistableBundle
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.net.HttpURLConnection
import java.net.URL
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.charset.StandardCharsets
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import java.util.concurrent.Future
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger

internal typealias TransferUpdateCb = (mgrCtx: Long, payload: ByteArray) -> Unit

/**
 * Persisted background HTTP transfer manager backed by Android `JobScheduler` /
 * `LibraryTransferService` on device (surviving app suspension and relaunch) and direct background
 * threads in hostless JVM unit tests (LLP 1279 step 5b).
 */
internal class LibraryTransferManager(
    private val storeDir: File,
    private val appContext: Context? = null,
    private val mgrCtx: Long = 0L,
    private val onUpdate: TransferUpdateCb = LibraryHttpNative::transferUpdate,
    private val onRelease: LibraryHttpRelease = LibraryHttpNative::releaseTransfers,
) {
    data class Record(
        val id: String,
        val direction: String,
        val method: String,
        val url: String,
        val headers: List<Pair<String, String>>,
        val filePath: String,
        var state: String,
        var bytesDone: Long,
        var bytesTotal: Long?,
        var status: Int?,
        var error: String?,
    )

    private val lock = Any()
    private val refs = AtomicInteger(1)
    private val closed = AtomicBoolean(false)
    private val storeFile = File(storeDir, "exact-bg-transfers.json")
    private val records = LinkedHashMap<String, Record>()
    private val running = ConcurrentHashMap<String, RunningTask>()
    private val executor: ExecutorService = Executors.newCachedThreadPool { r ->
        Thread(r, "ExactLibTransfer").apply { isDaemon = true }
    }

    private fun acquireRef(): Boolean {
        while (true) {
            val cur = refs.get()
            if (cur <= 0 || closed.get()) return false
            if (refs.compareAndSet(cur, cur + 1)) return true
        }
    }

    private fun releaseRef() {
        if (refs.decrementAndGet() == 0 && mgrCtx != 0L) {
            onRelease(mgrCtx)
        }
    }

    private class RunningTask {
        val cancelled = AtomicBoolean(false)
        @Volatile var conn: HttpURLConnection? = null
        @Volatile var future: Future<*>? = null
    }

    init {
        storeDir.mkdirs()
        loadPersisted()
        activeManagers[storeFile.absolutePath] = this
    }

    fun start(specBuf: ByteBuffer): ByteArray {
        val parsed = decodeSpec(specBuf)
            ?: return encodeResult(false, "malformed transfer spec")
        val (id, direction, method, url, filePath, headers) = parsed
        var total: Long? = null
        if (direction == "upload") {
            val f = File(filePath)
            if (!f.isFile) {
                return encodeResult(false, "upload file does not exist: $filePath")
            }
            total = f.length()
        }
        val rec = Record(
            id = id,
            direction = direction,
            method = method,
            url = url,
            headers = headers,
            filePath = filePath,
            state = "running",
            bytesDone = 0L,
            bytesTotal = total,
            status = null,
            error = null,
        )
        synchronized(lock) {
            records[id] = rec
            persistLocked()
        }
        if (!scheduleViaJobScheduler(rec)) {
            runDirect(rec)
        }
        return encodeResult(true, encodeRecordJson(rec))
    }

    fun list(): ByteArray {
        val snapshot = synchronized(lock) {
            loadPersistedLocked()
            records.values.sortedBy { it.id }
        }
        val sb = StringBuilder("[")
        snapshot.forEachIndexed { idx, rec ->
            if (idx > 0) sb.append(',')
            sb.append(encodeRecordJson(rec))
        }
        sb.append(']')
        return sb.toString().toByteArray(StandardCharsets.UTF_8)
    }

    fun status(id: String): ByteArray {
        val rec = synchronized(lock) {
            loadPersistedLocked()
            records[id]
        } ?: return ByteArray(0)
        return encodeRecordJson(rec).toByteArray(StandardCharsets.UTF_8)
    }

    fun cancel(id: String): Boolean {
        val rec = synchronized(lock) {
            val r = records[id] ?: return false
            if (r.state == "queued" || r.state == "running") {
                r.state = "cancelled"
                persistLocked()
            }
            r
        }
        running.remove(id)?.let { task ->
            task.cancelled.set(true)
            runCatching { task.conn?.disconnect() }
            task.future?.cancel(true)
        }
        cancelJobScheduler(id)
        emitUpdate(id, "cancelled", rec.bytesDone, rec.bytesTotal, null, null)
        return true
    }

    fun close() {
        if (!closed.compareAndSet(false, true)) return
        activeManagers.remove(storeFile.absolutePath, this)
        executor.shutdown()
        releaseRef()
    }

    private fun scheduleViaJobScheduler(rec: Record): Boolean {
        val ctx = appContext ?: return false
        return try {
            val scheduler = ctx.getSystemService(JobScheduler::class.java) ?: return false
            val extras = PersistableBundle().apply {
                putString("store_dir", storeDir.absolutePath)
                putString("transfer_id", rec.id)
            }
            val jobId = jobIdFor(rec.id)
            val builder = JobInfo.Builder(
                jobId,
                ComponentName(ctx, LibraryTransferService::class.java),
            )
                .setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY)
                .setExtras(extras)
            if (Build.VERSION.SDK_INT >= 31) {
                builder.setExpedited(true)
            }
            scheduler.schedule(builder.build()) == JobScheduler.RESULT_SUCCESS
        } catch (_: Throwable) {
            false
        }
    }

    private fun cancelJobScheduler(id: String) {
        val ctx = appContext ?: return
        runCatching {
            ctx.getSystemService(JobScheduler::class.java)?.cancel(jobIdFor(id))
        }
    }

    private fun jobIdFor(id: String): Int = (0x5452_0000 or (id.hashCode() and 0xFFFF))

    internal fun executeTransferSync(id: String) {
        val rec = synchronized(lock) {
            loadPersistedLocked()
            records[id]
        } ?: return
        if (rec.state != "queued" && rec.state != "running") return
        val task = RunningTask()
        running[id] = task
        runTransferBody(rec, task)
    }

    private fun runDirect(rec: Record) {
        val task = RunningTask()
        running[rec.id] = task
        task.future = executor.submit {
            runTransferBody(rec, task)
        }
    }

    private fun runTransferBody(rec: Record, task: RunningTask) {
        var staged: File? = null
        try {
            val conn = URL(rec.url).openConnection() as HttpURLConnection
            task.conn = conn
            conn.requestMethod = rec.method
            conn.instanceFollowRedirects = true
            conn.useCaches = false
            conn.connectTimeout = 60_000
            conn.readTimeout = 60_000
            for ((k, v) in rec.headers) {
                conn.addRequestProperty(k, v)
            }
            if (rec.direction == "upload") {
                val src = File(rec.filePath)
                val total = src.length()
                conn.doOutput = true
                conn.setFixedLengthStreamingMode(total)
                var sent = 0L
                var lastReported = 0L
                var lastReportNs = System.nanoTime()
                val buf = ByteArray(64 * 1024)
                FileInputStream(src).use { input ->
                    conn.outputStream.use { out ->
                        while (!task.cancelled.get()) {
                            val n = input.read(buf)
                            if (n <= 0) break
                            out.write(buf, 0, n)
                            sent += n
                            val now = System.nanoTime()
                            if (sent - lastReported >= 256 * 1024 || now - lastReportNs >= 100_000_000L) {
                                lastReported = sent
                                lastReportNs = now
                                updateProgress(rec.id, sent, total)
                            }
                        }
                    }
                }
                if (task.cancelled.get()) return
                val status = conn.responseCode
                runCatching { (if (status in 200..399) conn.inputStream else conn.errorStream)?.close() }
                completeTransfer(rec.id, status, sent, total)
            } else {
                val status = conn.responseCode
                val expected = conn.contentLengthLong.takeIf { it >= 0L }
                var received = 0L
                if (status in 200..299) {
                    val dest = File(rec.filePath)
                    dest.parentFile?.mkdirs()
                    val part = File(dest.parentFile, ".${dest.name}.exact-part-${System.nanoTime()}")
                    staged = part
                    var lastReported = 0L
                    var lastReportNs = System.nanoTime()
                    val buf = ByteArray(64 * 1024)
                    conn.inputStream.use { input ->
                        FileOutputStream(part).use { out ->
                            while (!task.cancelled.get()) {
                                val n = input.read(buf)
                                if (n <= 0) break
                                out.write(buf, 0, n)
                                received += n
                                val now = System.nanoTime()
                                if (received - lastReported >= 256 * 1024 || now - lastReportNs >= 100_000_000L) {
                                    lastReported = received
                                    lastReportNs = now
                                    updateProgress(rec.id, received, expected)
                                }
                            }
                        }
                    }
                    if (task.cancelled.get()) {
                        part.delete()
                        return
                    }
                    if (dest.exists()) dest.delete()
                    if (!part.renameTo(dest)) {
                        part.copyTo(dest, overwrite = true)
                        part.delete()
                    }
                    staged = null
                } else {
                    runCatching { conn.errorStream?.close() }
                }
                completeTransfer(rec.id, status, received, expected)
            }
        } catch (t: Throwable) {
            staged?.delete()
            if (!task.cancelled.get()) {
                failTransfer(rec.id, t.message ?: t.javaClass.simpleName)
            }
        } finally {
            task.conn = null
            running.remove(rec.id, task)
        }
    }

    private fun updateProgress(id: String, done: Long, total: Long?) {
        synchronized(lock) {
            val rec = records[id] ?: return
            if (rec.state == "cancelled") return
            rec.bytesDone = done
            rec.bytesTotal = total
        }
        emitUpdate(id, "progress", done, total, null, null)
    }

    private fun completeTransfer(id: String, status: Int, done: Long, total: Long?) {
        synchronized(lock) {
            val rec = records[id] ?: return
            if (rec.state == "cancelled") return
            rec.state = "completed"
            rec.status = status
            rec.bytesDone = done
            rec.bytesTotal = total
            persistLocked()
        }
        emitUpdate(id, "completed", done, total, status, null)
    }

    private fun failTransfer(id: String, message: String) {
        synchronized(lock) {
            val rec = records[id] ?: return
            if (rec.state == "cancelled") return
            rec.state = "failed"
            rec.error = message
            persistLocked()
        }
        emitUpdate(id, "failed", 0L, null, null, message)
    }

    private fun emitUpdate(
        id: String,
        kind: String,
        bytesDone: Long,
        bytesTotal: Long?,
        status: Int?,
        error: String?,
    ) {
        if (mgrCtx == 0L || !acquireRef()) return
        try {
            val sb = StringBuilder("{")
            sb.append("\"id\":").append(jsonStr(id))
            sb.append(",\"kind\":").append(jsonStr(kind))
            sb.append(",\"bytesDone\":").append(bytesDone)
            if (bytesTotal != null) sb.append(",\"bytesTotal\":").append(bytesTotal)
            if (status != null) sb.append(",\"status\":").append(status)
            if (error != null) sb.append(",\"error\":").append(jsonStr(error))
            sb.append('}')
            onUpdate(mgrCtx, sb.toString().toByteArray(StandardCharsets.UTF_8))
        } finally {
            releaseRef()
        }
    }

    private fun loadPersisted() {
        synchronized(lock) { loadPersistedLocked() }
    }

    private fun loadPersistedLocked() {
        if (!storeFile.isFile) return
        val text = runCatching { storeFile.readText(StandardCharsets.UTF_8) }.getOrNull() ?: return
        // Simple line-delimited JSON objects (one persisted record per line) so zero JSON deps are needed.
        for (line in text.lineSequence()) {
            val trimmed = line.trimEnd('\r', '\n')
            if (trimmed.isEmpty()) continue
            parseLineRecord(trimmed)?.let { rec ->
                if (!running.containsKey(rec.id)) {
                    records[rec.id] = rec
                }
            }
        }
    }

    private fun persistLocked() {
        val tmp = File(storeDir, "exact-bg-transfers.json.tmp")
        val sb = StringBuilder()
        for (rec in records.values) {
            sb.append(encodeLineRecord(rec)).append('\n')
        }
        runCatching {
            tmp.writeText(sb.toString(), StandardCharsets.UTF_8)
            if (storeFile.exists()) storeFile.delete()
            if (!tmp.renameTo(storeFile)) {
                tmp.copyTo(storeFile, overwrite = true)
                tmp.delete()
            }
        }
    }

    private fun encodeLineRecord(r: Record): String {
        val b64 = java.util.Base64.getEncoder()
        fun enc(s: String) = b64.encodeToString(s.toByteArray(StandardCharsets.UTF_8))
        val hdrs = r.headers.joinToString(",") { "${enc(it.first)}=${enc(it.second)}" }
        return listOf(
            enc(r.id),
            enc(r.direction),
            enc(r.method),
            enc(r.url),
            enc(r.filePath),
            enc(r.state),
            r.bytesDone.toString(),
            r.bytesTotal?.toString() ?: "",
            r.status?.toString() ?: "",
            r.error?.let(::enc) ?: "",
            hdrs,
        ).joinToString("\t")
    }

    private fun parseLineRecord(line: String): Record? {
        val parts = line.split('\t')
        if (parts.size < 10) return null
        val dec = java.util.Base64.getDecoder()
        fun s(i: Int) = String(dec.decode(parts[i]), StandardCharsets.UTF_8)
        return runCatching {
            val headers = ArrayList<Pair<String, String>>()
            val rawHdrs = parts.getOrNull(10).orEmpty()
            if (rawHdrs.isNotEmpty()) {
                for (pair in rawHdrs.split(',')) {
                    val eq = pair.indexOf('=')
                    if (eq > 0) {
                        headers.add(
                            String(dec.decode(pair.substring(0, eq)), StandardCharsets.UTF_8) to
                                String(dec.decode(pair.substring(eq + 1)), StandardCharsets.UTF_8)
                        )
                    }
                }
            }
            Record(
                id = s(0),
                direction = s(1),
                method = s(2),
                url = s(3),
                filePath = s(4),
                state = s(5),
                bytesDone = parts[6].toLongOrNull() ?: 0L,
                bytesTotal = parts[7].toLongOrNull(),
                status = parts[8].toIntOrNull(),
                error = parts[9].takeIf { it.isNotEmpty() }?.let { String(dec.decode(it), StandardCharsets.UTF_8) },
                headers = headers,
            )
        }.getOrNull()
    }

    private fun encodeRecordJson(r: Record): String {
        val sb = StringBuilder("{")
        sb.append("\"id\":").append(jsonStr(r.id))
        sb.append(",\"direction\":").append(jsonStr(r.direction))
        sb.append(",\"url\":").append(jsonStr(r.url))
        sb.append(",\"filePath\":").append(jsonStr(r.filePath))
        sb.append(",\"state\":").append(jsonStr(r.state))
        sb.append(",\"bytesDone\":").append(r.bytesDone)
        if (r.bytesTotal != null) sb.append(",\"bytesTotal\":").append(r.bytesTotal)
        if (r.status != null) sb.append(",\"status\":").append(r.status)
        if (r.error != null) sb.append(",\"error\":").append(jsonStr(r.error!!))
        sb.append('}')
        return sb.toString()
    }

    private fun jsonStr(s: String): String {
        val sb = StringBuilder(s.length + 2).append('"')
        for (ch in s) {
            when (ch) {
                '"' -> sb.append("\\\"")
                '\\' -> sb.append("\\\\")
                '\n' -> sb.append("\\n")
                '\r' -> sb.append("\\r")
                '\t' -> sb.append("\\t")
                else -> if (ch.code < 0x20) sb.append(String.format("\\u%04x", ch.code)) else sb.append(ch)
            }
        }
        return sb.append('"').toString()
    }

    private fun encodeResult(ok: Boolean, text: String): ByteArray {
        val bytes = text.toByteArray(StandardCharsets.UTF_8)
        val out = ByteArray(1 + bytes.size)
        out[0] = if (ok) 1 else 0
        System.arraycopy(bytes, 0, out, 1, bytes.size)
        return out
    }

    private data class DecodedSpec(
        val id: String,
        val direction: String,
        val method: String,
        val url: String,
        val filePath: String,
        val headers: List<Pair<String, String>>,
    )

    private fun decodeSpec(buf: ByteBuffer): DecodedSpec? {
        val slice = buf.duplicate().order(ByteOrder.LITTLE_ENDIAN)
        fun readInt(): Int? = if (slice.remaining() >= 4) slice.int else null
        fun readStr(): String? {
            val len = readInt() ?: return null
            if (len < 0 || len > slice.remaining()) return null
            val b = ByteArray(len)
            slice.get(b)
            return String(b, StandardCharsets.UTF_8)
        }
        val id = readStr() ?: return null
        val direction = readStr() ?: return null
        val method = readStr() ?: return null
        val url = readStr() ?: return null
        val filePath = readStr() ?: return null
        val count = readInt() ?: return null
        if (count < 0) return null
        val headers = ArrayList<Pair<String, String>>(count)
        for (i in 0 until count) {
            val k = readStr() ?: return null
            val v = readStr() ?: return null
            headers.add(k to v)
        }
        return if (slice.remaining() == 0) DecodedSpec(id, direction, method, url, filePath, headers) else null
    }

    companion object {
        internal val activeManagers = ConcurrentHashMap<String, LibraryTransferManager>()
    }
}

/** Android `JobService` running persisted background HTTP transfers across app suspension. */
class LibraryTransferService : JobService() {
    private val jobs = ConcurrentHashMap<Int, Thread>()

    override fun onStartJob(params: JobParameters): Boolean {
        val storePath = params.extras.getString("store_dir") ?: return false
        val id = params.extras.getString("transfer_id") ?: return false
        val t = Thread({
            try {
                val storeDir = File(storePath)
                val mgr = LibraryTransferManager.activeManagers[File(storeDir, "exact-bg-transfers.json").absolutePath]
                    ?: LibraryTransferManager(storeDir, applicationContext)
                mgr.executeTransferSync(id)
            } finally {
                jobs.remove(params.jobId)
                jobFinished(params, false)
            }
        }, "ExactTransferJob-$id").apply { isDaemon = true }
        jobs[params.jobId] = t
        t.start()
        return true
    }

    override fun onStopJob(params: JobParameters): Boolean {
        jobs.remove(params.jobId)?.interrupt()
        return true
    }
}
