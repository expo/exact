package exact.android

import android.content.res.AssetManager
import android.util.Log
import java.io.ByteArrayInputStream
import java.io.File
import java.io.FileNotFoundException
import java.io.IOException
import java.io.InputStream
import java.util.concurrent.Callable
import java.util.concurrent.Future
import java.util.concurrent.ScheduledThreadPoolExecutor
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean

internal object DeliveryNative {
    init {
        System.loadLibrary("exact_delivery")
    }

    @JvmStatic external fun open(bootstrap: ByteArray, embedded: ByteArray, root: String, priorBoot: Long): Long
    @JvmStatic external fun files(handle: Long, names: String): Array<ByteArray?>?
    @JvmStatic external fun refuse(handle: Long)
    @JvmStatic external fun shown(handle: Long)
    @JvmStatic external fun healthy(handle: Long)
    @JvmStatic external fun crashed(handle: Long): Boolean
    @JvmStatic external fun stage(handle: Long, metadata: ByteArray): ByteArray
    @JvmStatic external fun blob(handle: Long, digest: String, file: String)
    @JvmStatic external fun activate(handle: Long)
    @JvmStatic external fun status(handle: Long): ByteArray
}

/** The files a build derives from one plan. An update replaces all of them or none. */
private val PLAN_FILES = listOf("app.plan", "app.ibc")

/**
 * The files a launch runs from: the APK's assets, with [PLAN_FILES] taken from one update if
 * one is selected. Opening one of those waits for the selection.
 */
internal class ReleaseFiles(
    private val apk: AssetManager,
    private val update: Future<Map<String, ByteArray?>?>,
) {
    val isUpdate: Boolean get() = update.get() != null

    fun open(name: String): InputStream {
        if (name !in PLAN_FILES) return apk.open(name)
        val files = update.get() ?: return apk.open(name)
        return ByteArrayInputStream(files[name] ?: throw FileNotFoundException("The update has no $name"))
    }
}

/** The application of an APK with `delivery.json`. One release serves all its windows. */
class ExactDeliveryApplication : ExactApplication() {
    /** Opened by the first activity, so a process started for anything else records no launch. */
    internal val delivery by lazy { ExactDelivery(this) }

    override fun sharedAppHandle(planBytes: ByteArray): Long = delivery.appHandle(planBytes)
}

internal class ExactDelivery(private val app: ExactDeliveryApplication) {
    // Every call that can wait for the disk runs here, apart from the download's.
    private val work = ScheduledThreadPoolExecutor(1) { Thread(it, "ExactDelivery") }.apply {
        setKeepAliveTime(1, TimeUnit.SECONDS)
        allowCoreThreadTimeOut(true)
    }
    @Volatile private var session = 0L
    private val shown = AtomicBoolean()
    private var appHandle = 0L

    @Volatile
    var files = ReleaseFiles(app.assets, work.submit(Callable { launch() }))
        private set

    /** Opens the store and selects a release. Any failure runs the embedded one. */
    private fun launch(): Map<String, ByteArray?>? = try {
        val root = File(app.noBackupFilesDir, "exact-delivery")
        session = DeliveryNative.open(asset("delivery.json"), asset("delivery-assets.json"), root.path, 0)
        selected()
    } catch (failure: Throwable) {
        embedded(failure)
    }

    private fun asset(name: String) = app.assets.open(name).use { it.readBytes() }

    /** Every file of the selected update, or null for the embedded release. */
    private fun selected(): Map<String, ByteArray?>? =
        DeliveryNative.files(session, PLAN_FILES.joinToString("\n"))?.let { PLAN_FILES.zip(it).toMap() }

    private fun embedded(failure: Throwable): Map<String, ByteArray?>? {
        Log.w(TAG, "Running the embedded release: ${failure.message}")
        return null
    }

    /**
     * Drops an update that could not open a session. False if the embedded release failed, or
     * if another window already shows this release.
     */
    @Synchronized
    fun refuse(failure: Exception?): Boolean {
        if (shown.get() || !files.isUpdate) return false
        Log.w(TAG, "The app refused the update: ${failure?.message}")
        // Another window can hold the refused app, so its native object stays.
        appHandle = 0L
        files = ReleaseFiles(app.assets, work.submit(Callable {
            try {
                DeliveryNative.refuse(session)
                selected()
            } catch (failure: Throwable) {
                embedded(failure)
            }
        }))
        return true
    }

    @Synchronized
    fun appHandle(plan: ByteArray): Long {
        if (appHandle == 0L) {
            Native.ensureLoaded()
            appHandle = if (ROOT_SETTINGS) {
                createApp(plan, app.getSharedPreferences("exact.state", android.content.Context.MODE_PRIVATE))
            } else {
                Native.appCreate(plan)
            }
        }
        return appHandle
    }

    /**
     * The first frame: starts the health window and the launch's one check for an update.
     * It runs on the UI thread, so it takes no lock.
     */
    fun shown() {
        if (!shown.compareAndSet(false, true)) return
        work.execute {
            if (session == 0L) return@execute
            attempt { DeliveryNative.shown(session) }
            work.schedule({ attempt { DeliveryNative.healthy(session) } }, 30, TimeUnit.SECONDS)
            Thread({
                android.os.Process.setThreadPriority(android.os.Process.THREAD_PRIORITY_BACKGROUND)
                attempt { UpdateDownload(app, session).run() }
            }, "ExactUpdate").start()
        }
    }

    private inline fun attempt(step: () -> Unit) {
        try {
            step()
        } catch (failure: IOException) {
            Log.w(TAG, "No update: ${failure.message}")
        } catch (failure: IllegalStateException) {
            Log.w(TAG, "No update: ${failure.message}")
        }
    }

    internal companion object {
        const val TAG = "ExactDelivery"
    }
}

private val ExactActivity.delivery get() = (application as ExactDeliveryApplication).delivery

internal fun ExactActivity.releaseFiles(): ReleaseFiles = delivery.files

internal fun ExactActivity.releaseShown() = delivery.shown()

/**
 * Opens a session from the selected release. An update that cannot open one is dropped, and
 * the release before it opens in the same launch.
 */
internal inline fun ExactActivity.openRelease(open: (ReleaseFiles) -> Long): Long {
    val delivery = (application as ExactDeliveryApplication).delivery
    // Windows open in turn: a second one must not pair its plan with a release dropped meanwhile.
    synchronized(delivery) {
        while (true) {
            val refusal = try {
                val session = open(delivery.files)
                if (session != 0L) return session
                null
            } catch (failure: IOException) {
                failure
            } catch (failure: IllegalStateException) {
                failure
            }
            if (!delivery.refuse(refusal)) {
                if (refusal != null) throw refusal
                return 0L
            }
        }
    }
}
