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

    @JvmStatic external fun open(bootstrap: ByteArray, embedded: ByteArray, root: String, prior: Long, crashed: Long): Long
    @JvmStatic external fun boot(handle: Long): Long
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
private val PLAN_FILES = listOf("app.plan", "app.ibc", "vectors.bin")

/** [PLAN_FILES] of the selected update, or of the APK. Opening one waits for the selection. */
internal class ReleaseFiles(private val apk: AssetManager) {
    /** The selected update's files by name, or null when the embedded release runs. */
    @Volatile lateinit var update: Future<Map<String, ByteArray?>?>

    fun open(name: String): InputStream {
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
    /** Names the launch of the update that runs. 0 for the embedded release. */
    private var boot = 0L
    private val shown = AtomicBoolean()
    /** A window runs this release, so no other window can replace it. */
    private var opened = false
    private var appHandle = 0L

    val files = ReleaseFiles(app.assets).apply { update = work.submit(Callable { launch() }) }

    /** Opens the store and selects a release. Any failure runs the embedded one. */
    private fun launch(): Map<String, ByteArray?>? = try {
        val root = File(app.noBackupFilesDir, "exact-delivery")
        val prior = PriorExit.read(app)
        session = DeliveryNative.open(
            asset("delivery.json"), asset("delivery-assets.json"), root.path, prior.boot, prior.crashed,
        )
        val next = Thread.getDefaultUncaughtExceptionHandler()
        Thread.setDefaultUncaughtExceptionHandler { thread, failure ->
            DeliveryNative.crashed(session)
            next?.uncaughtException(thread, failure)
        }
        selected()
    } catch (failure: Throwable) {
        embedded(failure)
    }

    private fun asset(name: String) = app.assets.open(name).use { it.readBytes() }

    /**
     * Every file of the selected update, or null for the embedded release. A launch that cannot
     * read its update never reports a first frame, so it counts against the update.
     */
    private fun selected(): Map<String, ByteArray?>? {
        boot = 0L
        val files = DeliveryNative.files(session, PLAN_FILES.joinToString("\n")) ?: return null
        boot = DeliveryNative.boot(session)
        PriorExit.name(app, boot)
        return PLAN_FILES.zip(files).toMap()
    }

    private fun embedded(failure: Throwable): Map<String, ByteArray?>? {
        Log.w(TAG, "Running the embedded release: ${failure.message}")
        return null
    }

    @Synchronized
    fun opened() {
        opened = true
    }

    /**
     * Drops an update that could not open a session. False if the embedded release failed, or
     * if another window already runs this release.
     */
    @Synchronized
    fun refuse(failure: Exception?): Boolean {
        if (opened || files.update.get() == null) return false
        Log.w(TAG, "The app refused the update: ${failure?.message}")
        // Another window can hold the refused app, so its native object stays.
        appHandle = 0L
        files.update = work.submit(Callable {
            try {
                DeliveryNative.refuse(session)
                selected()
            } catch (failure: Throwable) {
                embedded(failure)
            }
        })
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
            if (boot != 0L) {
                attempt { DeliveryNative.shown(session) }
                work.schedule({ attempt { DeliveryNative.healthy(session) } }, 30, TimeUnit.SECONDS)
            }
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
 * Opens a session from the selected release at [url]. An update that cannot open one is
 * dropped, and the release before it opens in the same launch.
 */
internal inline fun ExactActivity.openRelease(url: String, open: (ReleaseFiles, String) -> Long): Long {
    val delivery = (application as ExactDeliveryApplication).delivery
    // Windows open in turn: a second one must not pair its plan with a release dropped meanwhile.
    synchronized(delivery) {
        var start = url
        while (true) {
            val refusal = try {
                val session = open(delivery.files, start)
                if (session != 0L) {
                    delivery.opened()
                    return session
                }
                null
            } catch (failure: IOException) {
                failure
            } catch (failure: IllegalStateException) {
                failure
            }
            if (start != "/") {
                // Another app can choose the URL, so its refusal says nothing about the release.
                Log.w(ExactDelivery.TAG, "Opening the app without its link: ${refusal?.message}")
                start = "/"
                continue
            }
            if (!delivery.refuse(refusal)) {
                if (refusal != null) throw refusal
                return 0L
            }
            start = url
        }
    }
}
