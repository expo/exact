package dev.exact.canvas

import android.app.Activity
import android.appwidget.AppWidgetManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.FileObserver
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.system.Os
import java.io.File
import java.util.UUID

/**
 * Coordinates home-screen widget updates, OTA generation publication, API 35+ preview refreshes, and in-app pinning
 * without linking `:widgets` into `:canvas`: every interaction crosses the process boundary via [AppWidgetManager] and
 * explicit broadcasts, so widgetless APKs carry zero `:widgets` code or runtime work.
 */
object WidgetNotify {
    private const val ACTION_REFRESH_PREVIEWS = "dev.exact.widgets.REFRESH_PREVIEWS"
    private const val DEBOUNCE_MS = 500L
    private const val MAX_DEBOUNCE_WAIT_MS = 1_500L
    private const val IN_IGNORED = 0x00008000
    private const val STORE_GEN_FILE = "store-generation"
    private const val DRAIN_PENDING_FILE = "store-drain-pending"

    private val main = Handler(Looper.getMainLooper())
    private var pending: Runnable? = null
    private var firstDirtyAtMs = 0L
    private var observer: FileObserver? = null
    @Volatile private var cachedHasWidgets: Boolean? = null
    private val configured = java.util.concurrent.atomic.AtomicBoolean(false)
    private val drainLock = Any()
    private var activeDrainToken: String? = null
    @Volatile internal var drainDirect: (Int) -> Boolean = { ms ->
        runCatching { Native.storeDrain(ms) }.getOrDefault(false)
    }

    /** Reset process-wide caches in Robolectric unit tests. */
    internal fun resetForTests() {
        cachedHasWidgets = null
        configured.set(false)
        observer?.stopWatching()
        observer = null
        pending?.let { main.removeCallbacks(it) }
        pending = null
        firstDirtyAtMs = 0L
        synchronized(drainLock) { activeDrainToken = null }
        drainDirect = { ms -> runCatching { Native.storeDrain(ms) }.getOrDefault(false) }
    }

    /** Whether this APK declares at least one home-screen widget provider (Android 12+), cached per process. */
    fun hasWidgets(context: Context): Boolean {
        cachedHasWidgets?.let { return it }
        val present = if (Build.VERSION.SDK_INT < 31) {
            false
        } else {
            val manager = context.getSystemService(AppWidgetManager::class.java)
            manager?.getInstalledProvidersForPackage(context.packageName, null)?.isNotEmpty() == true
        }
        cachedHasWidgets = present
        return present
    }

    /**
     * Expose the widget state directory and APK cohort to `exact-painted`, watch for atomic store/storage/generation
     * updates while the app runs, and ask `:widgets` to publish API 35+ picker previews once per process.
     * No-op when the APK has no widgets.
     */
    internal fun configure(app: Context) {
        if (!hasWidgets(app)) return
        if (!configured.compareAndSet(false, true)) return
        val dir = File(app.noBackupFilesDir, "exact-widgets").apply { mkdirs() }
        Os.setenv("EXACT_WIDGET_STATE_DIR", dir.absolutePath, true)
        val info = app.packageManager.getPackageInfo(app.packageName, 0)
        Os.setenv("EXACT_WIDGET_APK_COHORT", "${info.longVersionCode}-${info.lastUpdateTime}", true)
        watch(app.applicationContext, dir)
        refreshPreviews(app.applicationContext)
    }

    private fun watch(app: Context, dir: File) {
        if (observer != null || Build.VERSION.SDK_INT < 29) return
        val mask = FileObserver.MOVED_TO or FileObserver.CLOSE_WRITE or FileObserver.DELETE or
            FileObserver.DELETE_SELF or FileObserver.MOVE_SELF
        val watcher = object : FileObserver(dir, mask) {
            override fun onEvent(event: Int, path: String?) {
                if ((event and (DELETE_SELF or MOVE_SELF or IN_IGNORED)) != 0) {
                    val self = this
                    main.post {
                        if (observer !== self) return@post
                        self.stopWatching()
                        observer = null
                        if (dir.mkdirs() || dir.isDirectory) watch(app, dir)
                    }
                    return
                }
                when (path) {
                    STORE_GEN_FILE -> debounced(app)
                    "generation.json" -> now(app, drained = null, refreshPreviews = true)
                }
            }
        }
        watcher.startWatching()
        observer = watcher
    }

    private fun stateDir(context: Context): File = File(context.noBackupFilesDir, "exact-widgets")

    private fun writeTokenAtomic(target: File, text: String): Boolean {
        var temp: File? = null
        return runCatching {
            target.parentFile?.mkdirs()
            val tmp = File(target.parentFile, ".${target.name}.${UUID.randomUUID()}.tmp")
            temp = tmp
            tmp.writeText(text)
            if (!tmp.renameTo(target)) {
                target.writeText(text)
                tmp.delete()
            }
            true
        }.getOrElse {
            runCatching { temp?.delete() }
            false
        }
    }

    /**
     * Advance `store-generation` to a fresh non-repeating token (e.g. after `@exact/search-index` mutates
     * `exact-content-index.json`). No-op when the APK declares no widgets.
     */
    fun bumpStoreGeneration(context: Context): Boolean {
        if (!hasWidgets(context)) return false
        val target = File(stateDir(context), STORE_GEN_FILE)
        val ok = writeTokenAtomic(target, UUID.randomUUID().toString())
        if (!ok) {
            // Fail closed by truncating/creating a 0-byte marker (never deleting back to absent "").
            runCatching { target.parentFile?.mkdirs(); java.io.FileOutputStream(target, false).close() }
        }
        return ok
    }

    /**
     * Schedule a coalesced widget update 500 ms after the last write, capped at [MAX_DEBOUNCE_WAIT_MS] from the first
     * write in a continuous burst so ongoing writes can never starve sign-out invalidation.
     */
    fun debounced(context: Context) {
        if (!hasWidgets(context)) return
        val app = context.applicationContext
        main.post {
            val now = SystemClock.elapsedRealtime()
            if (firstDirtyAtMs == 0L) firstDirtyAtMs = now
            val maxRemaining = (firstDirtyAtMs + MAX_DEBOUNCE_WAIT_MS - now).coerceAtLeast(0L)
            val delay = minOf(DEBOUNCE_MS, maxRemaining)
            pending?.let { main.removeCallbacks(it) }
            val task = Runnable {
                pending = null
                firstDirtyAtMs = 0L
                broadcastUpdate(app, refreshPreviews = false)
            }
            pending = task
            main.postDelayed(task, delay)
        }
    }

    /**
     * Immediately flush any pending debounced update and ask placed widgets to refresh.
     *
     * When [drained] is `false` (the stop-time store drain timed out), records a separate `store-drain-pending` marker
     * that the Rust writer never overwrites, immediately notifies `:widgets` to clear stale account data without
     * calling `Native.timeline`, and completes the drain directly on a daemon thread without blocking the owner thread.
     * When [drained] is `true`, clears any prior `store-drain-pending` marker after advancing `store-generation`.
     * When [drained] is `null` (e.g. an OTA `generation.json` update), leaves any in-flight drain marker untouched.
     */
    fun now(context: Context, drained: Boolean? = null, refreshPreviews: Boolean = false) {
        if (!hasWidgets(context)) return
        val app = context.applicationContext
        val dir = stateDir(app)
        val pendingMarker = File(dir, DRAIN_PENDING_FILE)
        fun invalidateFailClosed(): Boolean {
            runCatching { dir.mkdirs() }
            val truncatedPending = runCatching {
                java.io.FileOutputStream(pendingMarker, false).close()
                true
            }.getOrDefault(false)
            runCatching { java.io.FileOutputStream(File(dir, STORE_GEN_FILE), false).close() }
            return truncatedPending
        }
        when (drained) {
            false -> {
                val token = UUID.randomUUID().toString()
                var fellBackToEmpty = false
                var claimedOwnership = false
                synchronized(drainLock) {
                    if (writeTokenAtomic(pendingMarker, token)) {
                        activeDrainToken = token
                        claimedOwnership = true
                    } else if (invalidateFailClosed() && pendingMarker.exists() && pendingMarker.length() == 0L) {
                        // Fail closed if atomic write fails (e.g. disk full): 0-byte pending marker and truncated
                        // store-generation so :widgets sees null (pending/corrupt) and never serves stale data.
                        activeDrainToken = token
                        fellBackToEmpty = true
                        claimedOwnership = true
                    } else {
                        activeDrainToken = null
                    }
                }
                fun isStillOwned(): Boolean {
                    if (!claimedOwnership || activeDrainToken != token || !pendingMarker.exists()) return false
                    if (fellBackToEmpty) return pendingMarker.length() == 0L
                    val current = runCatching { pendingMarker.readText().trim() }.getOrNull() ?: return false
                    return current == token
                }
                Thread({
                    var settled = false
                    for (attempt in 0 until 3) {
                        val stillMine = synchronized(drainLock) { isStillOwned() }
                        if (!stillMine) return@Thread
                        if (drainDirect(10_000)) {
                            settled = true
                            break
                        }
                    }
                    if (settled) {
                        var cleared = false
                        synchronized(drainLock) {
                            if (isStillOwned()) {
                                // Advance store-generation BEFORE removing store-drain-pending so :widgets never sees
                                // a window where pending is absent while store-generation still holds the pre-drain token.
                                if (bumpStoreGeneration(app)) {
                                    if (pendingMarker.delete()) {
                                        activeDrainToken = null
                                        cleared = true
                                    } else {
                                        invalidateFailClosed()
                                    }
                                } else {
                                    invalidateFailClosed()
                                }
                            }
                        }
                        if (cleared) main.post { broadcastUpdate(app, refreshPreviews = false) }
                    }
                }, "exact-widget-drain").apply { isDaemon = true; start() }
            }
            true -> {
                synchronized(drainLock) {
                    activeDrainToken = null
                    if (pendingMarker.exists()) {
                        if (bumpStoreGeneration(app)) {
                            if (!pendingMarker.delete()) invalidateFailClosed()
                        } else {
                            invalidateFailClosed()
                        }
                    }
                }
            }
            null -> Unit
        }
        main.post {
            pending?.let { main.removeCallbacks(it) }
            pending = null
            firstDirtyAtMs = 0L
            broadcastUpdate(app, refreshPreviews)
        }
    }

    /** Ask `:widgets` to publish or update Android 15+ generated widget picker previews. */
    fun refreshPreviews(context: Context) {
        if (Build.VERSION.SDK_INT < 35) return
        val manager = context.getSystemService(AppWidgetManager::class.java) ?: return
        for (info in manager.getInstalledProvidersForPackage(context.packageName, null)) {
            context.sendBroadcast(Intent(ACTION_REFRESH_PREVIEWS).setComponent(info.provider))
        }
    }

    /** Request the default launcher to pin widget [kind] to the home screen. Throws if unsupported or unknown. */
    internal fun pin(activity: Activity, kind: String) {
        if (Build.VERSION.SDK_INT < 31 || kind.isEmpty()) {
            throw IllegalStateException("widget pinning unavailable")
        }
        val manager = activity.getSystemService(AppWidgetManager::class.java)
            ?: throw IllegalStateException("AppWidgetManager unavailable")
        if (!manager.isRequestPinAppWidgetSupported) {
            throw IllegalStateException("launcher does not support widget pinning")
        }
        val provider = manager.getInstalledProvidersForPackage(activity.packageName, null)
            .firstOrNull { info ->
                runCatching {
                    activity.packageManager.getReceiverInfo(info.provider, PackageManager.GET_META_DATA)
                        .metaData?.getString("dev.exact.widget.kind") == kind
                }.getOrDefault(false)
            }?.provider ?: throw IllegalStateException("no widget provider for kind $kind")
        if (!manager.requestPinAppWidget(provider, null, null)) {
            throw IllegalStateException("launcher declined widget pin for $kind")
        }
    }

    internal fun broadcastUpdate(context: Context, refreshPreviews: Boolean) {
        if (Build.VERSION.SDK_INT < 31) return
        val manager = context.getSystemService(AppWidgetManager::class.java) ?: return
        for (info in manager.getInstalledProvidersForPackage(context.packageName, null)) {
            if (refreshPreviews && Build.VERSION.SDK_INT >= 35) {
                context.sendBroadcast(Intent(ACTION_REFRESH_PREVIEWS).setComponent(info.provider))
            }
            val ids = manager.getAppWidgetIds(info.provider)
            if (ids.isEmpty()) continue
            context.sendBroadcast(
                Intent(AppWidgetManager.ACTION_APPWIDGET_UPDATE)
                    .setComponent(info.provider)
                    .putExtra(AppWidgetManager.EXTRA_APPWIDGET_IDS, ids),
            )
        }
    }
}
