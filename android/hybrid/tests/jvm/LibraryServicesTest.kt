// JVM host tests for `LibraryServices.kt` and `LibraryBackgroundService.kt`:
// verifies `BgCancelHandle` concurrency, `lifePusher` lock safety, `AndroidPromptController`
// scoped cancellation without callback hang, SAF picker cancellation, Activity recreation on
// rotation, and asset path validation (`LLP 1279 step 5`, `P12`).
package exact.android

import android.app.Activity
import android.content.ContentResolver
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.CancellationSignal
import android.os.Handler
import java.io.ByteArrayOutputStream
import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.charset.StandardCharsets
import java.util.concurrent.CompletableFuture
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicReference
import kotlin.concurrent.thread

private object ProbeNative {
    @JvmStatic external fun lifeNew(): Long
    @JvmStatic external fun lifeFreeCount(): Int
    @JvmStatic external fun lifeUafCount(): Int
    @JvmStatic external fun bgUafCount(): Int
    @JvmStatic external fun bgDoubleFreeCount(): Int
    @JvmStatic external fun bgLiveCount(): Int
}

private class FakeActivity(rootDir: File) : Activity() {
    private val appCtx = FakeAppContext(rootDir)
    @Volatile var lastRequestCode: Int = -1
    @Volatile var lastIntent: Intent? = null
    @Volatile var launched = CountDownLatch(1)

    override fun getApplicationContext(): Context = appCtx
    override fun getFilesDir(): File = appCtx.filesDir
    override fun getCacheDir(): File = appCtx.cacheDir
    override fun getNoBackupFilesDir(): File = appCtx.noBackupFilesDir
    override fun getContentResolver(): ContentResolver = appCtx.contentResolver
    override fun isFinishing(): Boolean = false
    override fun isDestroyed(): Boolean = false

    @Deprecated("test double")
    override fun startActivityForResult(intent: Intent?, requestCode: Int) {
        lastIntent = intent
        lastRequestCode = requestCode
        launched.countDown()
    }
}

private class FakeAppContext(private val root: File) : Context() {
    private val files = File(root, "files").apply { mkdirs() }
    private val cache = File(root, "cache").apply { mkdirs() }
    private val noBackup = File(root, "nobackup").apply { mkdirs() }
    private val resolver = object : ContentResolver() {
        override fun takePersistableUriPermission(uri: Uri, modeFlags: Int) = Unit
    }

    override fun getApplicationContext(): Context = this
    override fun getFilesDir(): File = files
    override fun getCacheDir(): File = cache
    override fun getNoBackupFilesDir(): File = noBackup
    override fun getContentResolver(): ContentResolver = resolver
}

private fun check(cond: Boolean, msg: String) {
    if (!cond) throw AssertionError(msg)
}

private fun encodePickPayload(isDir: Boolean = false): ByteArray {
    val buf = ByteBuffer.allocate(3 + 4).order(ByteOrder.LITTLE_ENDIAN)
    buf.put(if (isDir) 1 else 0)
    buf.put(0)
    buf.put(0)
    buf.putInt(0)
    return buf.array()
}

private fun decodeError(reply: ByteArray?): Pair<String, String> {
    check(reply != null && reply.isNotEmpty() && reply[0].toInt() == 2, "expected error reply")
    val bytes = reply!!
    val buf = ByteBuffer.wrap(bytes, 1, bytes.size - 1).order(ByteOrder.LITTLE_ENDIAN)
    val cLen = buf.int
    val code = ByteArray(cLen).also(buf::get).toString(StandardCharsets.UTF_8)
    val mLen = buf.int
    val msg = ByteArray(mLen).also(buf::get).toString(StandardCharsets.UTF_8)
    return code to msg
}

object LibraryServicesTest {
    @JvmStatic
    fun main(args: Array<String>) {
        System.load(args[0])
        val root = File(args[1]).apply { mkdirs() }
        testBgCancelHandleConcurrency()
        testLifePusherSynchronization()
        testPromptControllerScopedCancellation()
        testSafPickerCancellationAndRotation(root)
        testAssetPathValidation(root)
        println("LibraryServicesTest passed")
    }

    private fun testBgCancelHandleConcurrency() {
        repeat(300) {
            val h = BgCancelHandle(LibraryServicesNative.bgCancelNew())
            val start = CountDownLatch(1)
            val t = thread {
                start.await()
                h.trigger()
            }
            start.countDown()
            h.close()
            h.trigger() // late trigger after close must be a safe no-op
            t.join(2000)
            check(!t.isAlive, "trigger thread hung")
        }
        check(ProbeNative.bgUafCount() == 0, "bgCancelTrigger ran after bgCancelFree")
        check(ProbeNative.bgDoubleFreeCount() == 0, "bgCancelFree ran more than once")
        check(ProbeNative.bgLiveCount() == 0, "BgCancelHandle leaked native handles")
    }

    private fun testLifePusherSynchronization() {
        val dir = File.createTempFile("exact-life-", "").apply {
            delete()
            mkdirs()
        }
        val act = FakeActivity(dir)
        val host = LibraryServicesHost(act.applicationContext, act)
        host.attachLifePusher(ProbeNative.lifeNew())
        val stop = AtomicBoolean(false)
        val pushed = AtomicInteger(0)
        val threads = (0 until 4).map {
            thread {
                while (!stop.get()) {
                    host.pushLife(1)
                    if (pushed.incrementAndGet() > 500) break
                }
            }
        }
        Thread.sleep(5)
        host.close()
        host.close() // idempotent
        stop.set(true)
        threads.forEach { it.join(2000) }
        check(ProbeNative.lifeFreeCount() == 1, "lifePusher must be freed strictly once")
        check(ProbeNative.lifeUafCount() == 0, "pushLife ran after freeLife")
        dir.deleteRecursively()
    }

    private fun testPromptControllerScopedCancellation() {
        val dir = File.createTempFile("exact-prompt-", "").apply {
            delete()
            mkdirs()
        }
        val act = FakeActivity(dir)
        val closed = AtomicBoolean(false)
        val ctrl = AndroidPromptController(act.applicationContext, { act }, { closed.get() })

        fun startPrompt(opening: Long, req: Long): CompletableFuture<Throwable?> {
            val out = CompletableFuture<Throwable?>()
            thread {
                try {
                    ctrl.authenticate(ScopeKey(opening, req), 1, "Unlock", null)
                    out.complete(null)
                } catch (t: Throwable) {
                    out.complete(t)
                }
            }
            return out
        }

        // Wait until all 3 authenticate() calls have posted onto Handler (so they are in `active`).
        val f11 = startPrompt(1, 1)
        val f12 = startPrompt(1, 2)
        val f21 = startPrompt(2, 1)
        Handler.waitPosted(3)

        // Cancel only (1, 1): unblocks immediately even though BiometricPrompt never calls back.
        ctrl.cancel(1, 1)
        val e11 = f11.get(2, TimeUnit.SECONDS) as? ServiceCallException
        check(e11?.code == "E_CANCELLED", "expected E_CANCELLED for (1,1), got $e11")
        check(!f12.isDone && !f21.isDone, "cancelling (1,1) must not cancel sibling prompts")

        // Cancel opening 1 (request=0): unblocks (1, 2) and leaves opening 2 running.
        ctrl.cancel(1, 0)
        val e12 = f12.get(2, TimeUnit.SECONDS) as? ServiceCallException
        check(e12?.code == "E_CANCELLED", "expected E_CANCELLED for (1,2), got $e12")
        check(!f21.isDone, "cancelling opening 1 must not cancel opening 2")

        // Activity destroy / rotation -> cancelAll unblocks opening 2 promptly.
        closed.set(true)
        ctrl.cancelAll()
        val e21 = f21.get(2, TimeUnit.SECONDS) as? ServiceCallException
        check(e21?.code == "E_CANCELLED", "expected E_CANCELLED for (2,1) on cancelAll, got $e21")
        Handler.clearPosted()
        dir.deleteRecursively()
    }

    private fun testSafPickerCancellationAndRotation(root: File) {
        val act1 = FakeActivity(root)
        val host1 = LibraryServicesHost(act1.applicationContext, act1)

        // 1. Single pick call cancelled via OP_CANCEL_PICK (call drop).
        val pick1 = CompletableFuture<ByteArray?>()
        thread { pick1.complete(host1.call(11, 1L, 10L, encodePickPayload())) }
        Handler.runNext()
        check(act1.launched.await(2, TimeUnit.SECONDS), "activity1 did not launch SAF picker")
        host1.call(12, 1L, 10L, ByteArray(0))
        val (code1, _) = decodeError(pick1.get(2, TimeUnit.SECONDS))
        check(code1 == "E_CANCELLED", "OP_CANCEL_PICK must return E_CANCELLED, got $code1")

        // 2. Activity destroy / recreation (rotation) while a SAF picker is open.
        act1.launched = CountDownLatch(1)
        val pick2 = CompletableFuture<ByteArray?>()
        thread { pick2.complete(host1.call(11, 1L, 11L, encodePickPayload())) }
        Handler.runNext()
        check(act1.launched.await(2, TimeUnit.SECONDS), "activity1 did not launch second SAF picker")

        host1.close() // ExactActivity.onDestroy()
        val (code2, _) = decodeError(pick2.get(2, TimeUnit.SECONDS))
        check(code2 == "E_CANCELLED", "close() on rotation must cancel active SAF picker, got $code2")

        // Closed host refuses new picks immediately.
        val (codeClosed, _) = decodeError(host1.call(11, 1L, 12L, encodePickPayload()))
        check(codeClosed == "E_CANCELLED", "closed host must return E_CANCELLED")

        // 3. Recreated Activity creates a fresh LibraryServicesHost and completes a pick cleanly.
        val act2 = FakeActivity(root)
        val host2 = LibraryServicesHost(act2.applicationContext, act2)
        val pick3 = CompletableFuture<ByteArray?>()
        thread { pick3.complete(host2.call(11, 2L, 1L, encodePickPayload())) }
        Handler.runNext()
        check(act2.launched.await(2, TimeUnit.SECONDS), "recreated activity2 did not launch SAF picker")
        val uri = Uri.parse("content://com.android.externalstorage.documents/document/primary%3Ahello.txt")
        val resultIntent = Intent().apply { data = uri }
        val handled = host2.onActivityResult(act2.lastRequestCode, Activity.RESULT_OK, resultIntent)
        check(handled, "recreated host2 must handle its own SAF requestCode")
        val okBytes = pick3.get(2, TimeUnit.SECONDS)
        check(okBytes != null && okBytes.isNotEmpty() && okBytes[0].toInt() == 0, "expected ok SAF reply")
        val raw = okBytes!!
        val buf = ByteBuffer.wrap(raw, 1, raw.size - 1).order(ByteOrder.LITTLE_ENDIAN)
        val count = buf.int
        check(count == 1, "expected 1 picked URI, got $count")
        val bmLen = buf.int
        val bm = ByteArray(bmLen).also(buf::get).toString(StandardCharsets.UTF_8)
        check(bm == uri.toString(), "bookmark mismatch: $bm")
        host2.close()
    }

    private fun testAssetPathValidation(root: File) {
        val act = FakeActivity(root)
        val files = AndroidAppFiles(act.applicationContext)
        for (bad in listOf("../secret", "a\\b", "foo\u0000bar", "")) {
            val threw = try {
                files.readAsset(bad)
                false
            } catch (e: ServiceCallException) {
                e.code == "E_INVALID"
            }
            check(threw, "invalid asset path `$bad` was not rejected with E_INVALID")
        }
    }
}
