package dev.exact.widgets

import android.annotation.TargetApi
import android.app.AlarmManager
import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProviderInfo
import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.HandlerThread
import android.os.Looper
import android.os.Parcel
import android.os.SystemClock
import android.util.Log
import android.util.SizeF
import android.widget.RemoteViews
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.security.MessageDigest
import java.util.concurrent.atomic.AtomicBoolean

/**
 * The `:widgets` process's one worker (LLP 1126.003 D5): every refresh and render runs on its thread, in order, so a
 * request that arrives while a kind refreshes is served by another refresh after it, never by the earlier read. A
 * broadcast's work is bounded by [DEADLINE] from its receipt: a timer on the main thread finishes the broadcast then if
 * the worker has not.
 */
@TargetApi(31)
internal object Widgets {
    private const val TAG = "exact-widgets"

    /** A broadcast's whole budget, inside Android's 10 seconds. */
    private const val DEADLINE = 8_000L

    /** A refresh's budget from a warm process (WidgetKit's), and the first after a cold start, which loads the library. */
    private const val WARM = 900L
    private const val COLD = 3_000L

    /** The lead under which a render's alarm is set at its instant rather than halfway ([approach]). */
    private const val LAST_LEAD = 60_000.0

    /** The content margin a side, in dp, which the entry is laid out inside (D3). */
    const val INSET = 16f

    private val thread = HandlerThread("exact-widgets").apply { start() }
    private val worker = Handler(thread.looper)
    private val main = Handler(Looper.getMainLooper())
    private val envConfigured = AtomicBoolean(false)
    private var warm = false

    private val nativeConfinedReader: (File, List<String>) -> ByteArray? = { base, parts ->
        Native.readConfined(base.absolutePath.toByteArray(), parts.joinToString("/").toByteArray())
    }
    private fun nativeOtaAssetReader(gen: Store.DeliveredGeneration?): (File, String) -> ByteArray? =
        if (gen == null) {
            { _, _ -> null }
        } else {
            { _, rel ->
                Native.readDeliveredAsset(
                    gen.base.absolutePath.toByteArray(),
                    gen.rel.toByteArray(),
                    rel.toByteArray(),
                )
            }
        }

    /** Refresh [kind] (when [refresh]) and render [ids] of it (every placement when null), then finish [pending]. */
    fun request(
        context: Context,
        kind: String,
        refresh: Boolean,
        ids: IntArray?,
        pending: BroadcastReceiver.PendingResult?,
        publishPreview: Boolean = false,
    ) {
        enqueue(context, kind, pending, allowPastDeadline = true) { app, deadline ->
            run(app, kind, refresh, ids, deadline)
            if (publishPreview && Build.VERSION.SDK_INT >= 35) {
                if (deadline - SystemClock.elapsedRealtime() > PREVIEW_BUDGET_MARGIN_MS) {
                    runCatching { updatePreview(app, kind) }.onFailure { Log.w(TAG, "widget $kind preview: $it") }
                } else {
                    schedulePreviewRetry(app, kind, System.currentTimeMillis() + PREVIEW_DEFER_MS)
                }
            }
        }
    }

    /** Publish an Android 15+ generated picker preview for [kind] (no-op below API 35 or when unchanged). */
    fun publishPreview(context: Context, kind: String, pending: BroadcastReceiver.PendingResult?) {
        if (Build.VERSION.SDK_INT < 35) {
            pending?.finish()
            return
        }
        enqueue(
            context,
            kind,
            pending,
            onDropped = { app ->
                schedulePreviewRetry(app, kind, System.currentTimeMillis() + PREVIEW_REARM_MS)
            },
        ) { app, _ -> updatePreview(app, kind) }
    }

    /** Serialize `onDisabled` cleanup on the worker so it never races an in-flight refresh or alarm write. */
    fun disabled(context: Context, kind: String, pending: BroadcastReceiver.PendingResult?) {
        enqueue(context, kind, pending, allowPastDeadline = true) { app, _ ->
            val provider = providerOf(app, kind)
            val remaining = provider?.let {
                AppWidgetManager.getInstance(app).getAppWidgetIds(ComponentName(app, it))
            }
            if (remaining == null || remaining.isEmpty()) {
                cancelAlarm(app, kind)
                Store.clearKind(app, kind)
            }
        }
    }

    private fun enqueue(
        context: Context,
        kind: String,
        pending: BroadcastReceiver.PendingResult?,
        allowPastDeadline: Boolean = false,
        onDropped: ((Context) -> Unit)? = null,
        work: (Context, Long) -> Unit,
    ) {
        val app = context.applicationContext
        val done = AtomicBoolean(false)
        val finish = Runnable { if (done.compareAndSet(false, true)) pending?.finish() }
        main.postDelayed(finish, DEADLINE)
        val received = SystemClock.elapsedRealtime()
        val workDeadline = received + DEADLINE - 500L
        worker.post {
            try {
                if (allowPastDeadline || SystemClock.elapsedRealtime() - received < DEADLINE) {
                    work(app, workDeadline)
                } else {
                    onDropped?.invoke(app)
                }
            } catch (e: Throwable) {
                Log.e(TAG, "widget $kind", e)
            } finally {
                main.removeCallbacks(finish)
                finish.run()
            }
        }
    }

    private fun run(context: Context, kind: String, refresh: Boolean, ids: IntArray?, broadcastDeadline: Long) {
        val provider = providerOf(context, kind) ?: return
        val manager = AppWidgetManager.getInstance(context)
        val allPlaced = manager.getAppWidgetIds(ComponentName(context, provider))
        if (allPlaced.isEmpty()) {
            cancelAlarm(context, kind)
            return
        }
        val placed = ids?.filter { it in allPlaced }?.toIntArray() ?: allPlaced
        if (placed.isEmpty()) return

        val store = Store(context, kind)
        val row = Row.of(context, kind)
        var gen = Store.deliveredGeneration(context)
        var genKey = Store.generationKey(gen)
        val now = System.currentTimeMillis().toDouble()

        // Group placements by canonical configuration JSON so identical configs share one refresh.
        val groups = LinkedHashMap<String?, MutableList<Int>>()
        for (id in placed) {
            val saved = Store.configuration(context, id)?.let { runCatching { JSONObject(it) }.getOrNull() }
            val canonical = row?.canonicalize(saved)
            groups.getOrPut(canonical) { ArrayList() }.add(id)
        }

        var earliestDue = Double.POSITIVE_INFINITY
        var earliestInstant = Double.POSITIVE_INFINITY

        try {
            // Preserve earlier alarms (timeline refresh, next entry, and countdown/interval instant) for sibling
            // placements when handling a partial-ID update (resize / single refresh).
            if (ids != null) {
                val handledIds = placed.toHashSet()
                val curStoreGen = Store.storeGeneration(context)
                val seenSiblingConfigs = HashSet<String>()
                for (siblingId in allPlaced) {
                    if (siblingId in handledIds) continue
                    Store.instant(context, siblingId)?.takeIf { it.isFinite() }?.let {
                        earliestInstant = minOf(earliestInstant, maxOf(now, it))
                    }
                    val saved = Store.configuration(context, siblingId)?.let { runCatching { JSONObject(it) }.getOrNull() }
                    val siblingConfigKey = Store.configKey(row?.canonicalize(saved))
                    if (!seenSiblingConfigs.add(siblingConfigKey)) continue
                    val siblingDue = store.due(siblingConfigKey, genKey, curStoreGen)
                    if (siblingDue.isFinite()) earliestDue = minOf(earliestDue, maxOf(now, siblingDue))
                    store.timeline(siblingConfigKey, genKey, curStoreGen)?.next(now)?.let { earliestDue = minOf(earliestDue, it) }
                }
            }

            for ((canonical, groupIds) in groups) {
                val configKey = Store.configKey(canonical)
                val outcome = try {
                    resolveTimeline(
                        context, store, kind, provider, canonical, configKey,
                        gen, genKey, refresh, now, broadcastDeadline,
                    )
                } catch (e: Throwable) {
                    Log.w(TAG, "widget $kind: resolveTimeline: $e")
                    TimelineOutcome(
                        timeline = null,
                        due = now + Timeline.RETRY,
                        storeGeneration = null,
                        refreshFailed = true,
                        effectiveGen = gen,
                    )
                }
                // If delivered cohort became unavailable, adopt embedded cohort cleanly for rendering too.
                val activeGen = outcome.effectiveGen
                if (activeGen == null && gen != null) {
                    gen = null
                    genKey = Store.generationKey(null)
                }
                earliestDue = minOf(earliestDue, outcome.due)
                outcome.timeline?.next(now)?.let { earliestDue = minOf(earliestDue, it) }

                val pendingGen = Store.isStoreGenerationPending(outcome.storeGeneration)
                val showUnavailable = outcome.emptyTimeline || pendingGen || (
                    outcome.timeline == null &&
                        (row?.requiresSecrets == true || (outcome.storeGeneration!!.isNotEmpty() && outcome.refreshFailed))
                    )
                for (id in groupIds) {
                    val links = links(context, kind, provider, id)
                    try {
                        if (showUnavailable || Store.storeGeneration(context) != outcome.storeGeneration) {
                            Store.saveInstant(context, id, null)
                            manager.updateAppWidget(id, Inflater.unavailable(context, links.open()))
                        } else {
                            val next = render(
                                context, manager, kind, provider, id, canonical,
                                activeGen, outcome.timeline, outcome.storeGeneration, now,
                            )
                            Store.saveInstant(context, id, next)
                            next?.let { earliestInstant = minOf(earliestInstant, it) }
                        }
                    } catch (e: Throwable) {
                        Log.w(TAG, "widget $kind #$id: $e")
                        Store.saveInstant(context, id, null)
                        runCatching { manager.updateAppWidget(id, Inflater.unavailable(context, links.open())) }
                    }
                }
            }

            // Recover any pending rate-limited picker preview only after placements are updated and time remains.
            if (Build.VERSION.SDK_INT >= 35 &&
                Store.hasPendingPreviewRetry(context, kind) &&
                Store.previewCooldownUntil(context, kind) <= System.currentTimeMillis() &&
                broadcastDeadline - SystemClock.elapsedRealtime() > PREVIEW_BUDGET_MARGIN_MS
            ) {
                runCatching { updatePreview(context, kind) }.onFailure { Log.w(TAG, "widget $kind preview: $it") }
            }
        } finally {
            if (manager.getAppWidgetIds(ComponentName(context, provider)).isEmpty()) {
                cancelAlarm(context, kind)
            } else {
                val wake = minOf(earliestDue, approach(earliestInstant, now))
                alarm(context, kind, wake)
            }
        }
    }

    private class TimelineOutcome(
        val timeline: Timeline?,
        val due: Double,
        val storeGeneration: String?,
        val refreshFailed: Boolean,
        val effectiveGen: Store.DeliveredGeneration?,
        val emptyTimeline: Boolean = false,
    )

    private fun resolveTimeline(
        context: Context,
        store: Store,
        kind: String,
        provider: String,
        canonicalConfig: String?,
        configKey: String,
        initialGen: Store.DeliveredGeneration?,
        initialGenKey: String,
        refresh: Boolean,
        now: Double,
        broadcastDeadline: Long,
    ): TimelineOutcome {
        var gen = initialGen
        var genKey = initialGenKey
        // Snapshot the store generation once before any cache read so a sign-out between cache read and refresh
        // can never match the post-sign-out generation and reuse pre-sign-out data.
        val revisionAtStart = Store.storeGeneration(context)
        if (Store.isStoreGenerationPending(revisionAtStart)) {
            store.delete(configKey)
            return TimelineOutcome(
                timeline = null, due = now + Timeline.RETRY, storeGeneration = revisionAtStart,
                refreshFailed = true, effectiveGen = gen, emptyTimeline = false,
            )
        }
        var storeGen: String? = revisionAtStart
        val cached = store.timeline(configKey, genKey, revisionAtStart)
        val cachedDue = store.due(configKey, genKey, revisionAtStart)
        val cachedEmpty = store.isEmptyTimeline(configKey, genKey, revisionAtStart)
        if (!refresh && cachedDue > now && cachedDue.isFinite()) {
            return TimelineOutcome(
                cached, cachedDue, revisionAtStart,
                refreshFailed = cached == null, effectiveGen = gen, emptyTimeline = cachedEmpty,
            )
        }
        if (SystemClock.elapsedRealtime() >= broadcastDeadline) {
            return TimelineOutcome(
                cached, now + Timeline.RETRY, revisionAtStart,
                refreshFailed = cached == null, effectiveGen = gen, emptyTimeline = cachedEmpty,
            )
        }

        val budget = if (warm) WARM else COLD
        warm = true
        val deadline = minOf(SystemClock.elapsedRealtime() + budget, broadcastDeadline)
        var lastError: String? = null

        // Retry once if the app wrote to its store while our refresh ran, or if a delivered cohort just disappeared.
        for (attempt in 0..1) {
            val before = if (attempt == 0) revisionAtStart else Store.storeGeneration(context)
            if (Store.isStoreGenerationPending(before)) {
                store.delete(configKey)
                return TimelineOutcome(
                    timeline = null, due = now + Timeline.RETRY, storeGeneration = before,
                    refreshFailed = true, effectiveGen = gen, emptyTimeline = false,
                )
            }
            val remaining = (deadline - SystemClock.elapsedRealtime()).coerceAtLeast(100L)
            val answer = Native.timeline(
                dir(context),
                kind.toByteArray(),
                canonicalConfig?.toByteArray(),
                gen?.base?.absolutePath?.toByteArray(),
                gen?.rel?.toByteArray(),
                now,
                remaining,
            ).decodeToString()
            if (gen != null && isDeliveredCohortUnavailable(answer)) {
                gen = null
                genKey = Store.generationKey(null)
                if (attempt == 0 && SystemClock.elapsedRealtime() < deadline) continue
                lastError = "delivered cohort unavailable"
                break
            }
            val after = Store.storeGeneration(context)
            storeGen = after
            if (Store.isStoreGenerationPending(after) || before != after) {
                store.delete(configKey)
                if (!Store.isStoreGenerationPending(after) && attempt == 0 && SystemClock.elapsedRealtime() < deadline) continue
                lastError = "store changed during refresh"
                break
            }
            if (Timeline.isEmptyArray(answer)) {
                store.delete(configKey)
                val retryAt = now + Timeline.RETRY
                store.retry(configKey, genKey, after, retryAt, emptyTimeline = true)
                return TimelineOutcome(
                    timeline = null, due = retryAt, storeGeneration = after,
                    refreshFailed = false, effectiveGen = gen, emptyTimeline = true,
                )
            }
            try {
                val admitted = Timeline.admit(answer)
                val nextDue = admitted.refreshDue(now)
                if (after != null && AppWidgetManager.getInstance(context).getAppWidgetIds(ComponentName(context, provider)).isNotEmpty()) {
                    store.keep(configKey, genKey, after, admitted, nextDue)
                    val currentAfterKeep = Store.storeGeneration(context)
                    if (currentAfterKeep != after) {
                        // Never leave or reuse a pre-sign-out timeline tagged with an older store generation.
                        store.delete(configKey)
                        storeGen = currentAfterKeep
                        if (!Store.isStoreGenerationPending(currentAfterKeep) && attempt == 0 && SystemClock.elapsedRealtime() < deadline) continue
                        lastError = "store changed after refresh"
                        break
                    }
                }
                return TimelineOutcome(admitted, nextDue, after, refreshFailed = false, effectiveGen = gen)
            } catch (e: IllegalArgumentException) {
                lastError = e.message ?: "invalid timeline"
                break
            }
        }

        if (lastError != null) Log.w(TAG, "widget $kind: refresh: $lastError")
        storeGen = Store.storeGeneration(context)
        val retryAt = now + Timeline.RETRY
        if (Store.isStoreGenerationPending(storeGen)) {
            store.delete(configKey)
            return TimelineOutcome(null, retryAt, storeGen, refreshFailed = true, effectiveGen = gen, emptyTimeline = false)
        }
        store.retry(configKey, genKey, storeGen, retryAt)
        val reusable = store.timeline(configKey, genKey, storeGen)
        val stillEmpty = reusable == null && store.isEmptyTimeline(configKey, genKey, storeGen)
        return TimelineOutcome(reusable, retryAt, storeGen, refreshFailed = true, effectiveGen = gen, emptyTimeline = stillEmpty)
    }

    private fun isDeliveredCohortUnavailable(json: String): Boolean =
        runCatching { JSONObject(json).optString("error") == "delivered cohort unavailable" }.getOrDefault(false)

    /** Publish Android 15+ generated previews in the system widget picker, respecting rate limits and keyguard redaction. */
    private fun updatePreview(context: Context, kind: String) {
        if (Build.VERSION.SDK_INT < 35) return
        val provider = providerOf(context, kind) ?: return
        val row = Row.of(context, kind) ?: return
        var gen = Store.deliveredGeneration(context)
        var genKey = Store.generationKey(gen)
        val locales = context.resources.configuration.locales.toLanguageTags()
        val nowMs = System.currentTimeMillis()
        var stamp = "${Store.cohort(context)}|$genKey|$locales"
        val needHome = Store.previewStamp(context, kind, PREVIEW_HOME) != stamp
        val needKeyguard = Store.previewStamp(context, kind, PREVIEW_KEYGUARD) != stamp
        if (!needHome && !needKeyguard) {
            Store.clearPreviewCooldown(context, kind)
            cancelPreviewRetry(context, kind)
            return
        }
        val cooldownUntil = Store.previewCooldownUntil(context, kind)
        if (cooldownUntil > nowMs) {
            schedulePreviewRetry(context, kind, cooldownUntil)
            return
        }

        val previewSize = SizeF(row.defaultWidthDp, row.defaultHeightDp)
        val contentW = maxOf(1f, previewSize.width - 2 * INSET)
        val contentH = maxOf(1f, previewSize.height - 2 * INSET)
        val now = nowMs.toDouble()
        val canonical = row.canonicalize(null)
        // Pass props = null so Native.render uses the selected plan's baked sample preview (including OTA preview updates).
        var answerStr = Native.render(
            dir(context),
            kind.toByteArray(),
            null,
            canonical?.toByteArray(),
            gen?.base?.absolutePath?.toByteArray(),
            gen?.rel?.toByteArray(),
            floatArrayOf(contentW, contentH),
            now,
            context.resources.configuration.fontScale,
        ).decodeToString()
        if (gen != null && isDeliveredCohortUnavailable(answerStr)) {
            gen = null
            genKey = Store.generationKey(null)
            stamp = "${Store.cohort(context)}|$genKey|$locales"
            answerStr = Native.render(
                dir(context),
                kind.toByteArray(),
                null,
                canonical?.toByteArray(),
                null,
                null,
                floatArrayOf(contentW, contentH),
                now,
                context.resources.configuration.fontScale,
            ).decodeToString()
        }
        val answer = JSONObject(answerStr)
        if (answer.has("error")) return
        val rendered = answer.getJSONArray("sizes")
        if (rendered.length() == 0) return
        val root = Node.parse(rendered.getJSONObject(0).getJSONObject("root"))
        val assetRoots = gen?.let { listOf(it.dir) } ?: emptyList()
        val component = ComponentName(context, provider)
        publishPreviewForRoot(
            context = context,
            kind = kind,
            provider = provider,
            previewSize = previewSize,
            root = root,
            stamp = stamp,
            nowMs = nowMs,
            assetRoots = assetRoots,
            confinedReader = nativeConfinedReader,
            otaAssetReader = nativeOtaAssetReader(gen),
        ) { category, views ->
            runCatching {
                AppWidgetManager.getInstance(context).setWidgetPreview(component, category, views)
            }.getOrDefault(false)
        }
    }

    private fun hasPrivateNode(node: Node, inheritedPublic: Boolean = false): Boolean {
        val isPublic = when (node.privacy) {
            "public" -> true
            "private", "sensitive" -> false
            else -> inheritedPublic
        }
        if (!isPublic) return true
        if (node.lines.any { line -> line.runs.any { it.isRedacted(keyguard = true, nodePublic = isPublic) } }) return true
        return node.children.any { hasPrivateNode(it, isPublic) }
    }

    /**
     * Inflate and publish sample-only picker previews (`allowAppStorage = false`, `appId = null`), redacting
     * `WIDGET_CATEGORY_KEYGUARD` whenever the tree contains any private node, and scheduling a retry alarm on
     * Android rate-limit refusal.
     */
    internal fun publishPreviewForRoot(
        context: Context,
        kind: String,
        provider: String,
        previewSize: SizeF,
        root: Node,
        stamp: String,
        nowMs: Long,
        assetRoots: List<File> = emptyList(),
        confinedReader: (File, List<String>) -> ByteArray? = WidgetAssets::readConfinedJvm,
        otaAssetReader: (File, String) -> ByteArray? = { _, _ -> null },
        publisher: (Int, RemoteViews) -> Boolean,
    ): Boolean {
        val needHome = Store.previewStamp(context, kind, PREVIEW_HOME) != stamp
        val needKeyguard = Store.previewStamp(context, kind, PREVIEW_KEYGUARD) != stamp
        if (!needHome && !needKeyguard) {
            Store.clearPreviewCooldown(context, kind)
            cancelPreviewRetry(context, kind)
            return true
        }
        val links = links(context, kind, provider, 0)
        val now = nowMs.toDouble()
        val elapsed = SystemClock.elapsedRealtime()
        val hasPrivate = hasPrivateNode(root)

        fun inflatePreview(keyguard: Boolean): RemoteViews? = inflateWithinBudget(
            context, links, now, elapsed, appId = null,
            sizes = listOf(previewSize), roots = listOf(root),
            assetRoots = assetRoots, keyguard = keyguard,
            allowAppStorage = false,
            confinedReader = confinedReader,
            otaAssetReader = otaAssetReader,
        )

        fun rateLimited(): Boolean {
            val retryAt = nowMs + PREVIEW_COOLDOWN_MS
            Store.recordPreviewCooldown(context, kind, retryAt)
            schedulePreviewRetry(context, kind, retryAt)
            return false
        }

        if (!hasPrivate && needHome && needKeyguard) {
            val views = inflatePreview(keyguard = true) ?: return false
            val combined = AppWidgetProviderInfo.WIDGET_CATEGORY_HOME_SCREEN or AppWidgetProviderInfo.WIDGET_CATEGORY_KEYGUARD
            if (!publisher(combined, views)) return rateLimited()
            Store.recordPreviewStamp(context, kind, PREVIEW_HOME, stamp)
            Store.recordPreviewStamp(context, kind, PREVIEW_KEYGUARD, stamp)
            Store.clearPreviewCooldown(context, kind)
            cancelPreviewRetry(context, kind)
            return true
        }

        if (needKeyguard) {
            val keyguardViews = inflatePreview(keyguard = true) ?: return false
            if (!publisher(AppWidgetProviderInfo.WIDGET_CATEGORY_KEYGUARD, keyguardViews)) return rateLimited()
            Store.recordPreviewStamp(context, kind, PREVIEW_KEYGUARD, stamp)
        }
        if (needHome) {
            val homeViews = inflatePreview(keyguard = false) ?: return false
            if (!publisher(AppWidgetProviderInfo.WIDGET_CATEGORY_HOME_SCREEN, homeViews)) return rateLimited()
            Store.recordPreviewStamp(context, kind, PREVIEW_HOME, stamp)
        }
        Store.clearPreviewCooldown(context, kind)
        cancelPreviewRetry(context, kind)
        return true
    }

    /**
     * When to wake for a render due at [instant]. Inexact alarms are subject to Android's batching window (which on
     * API 31+ can still defer beyond the requested trigger under Doze/power limits). Until the instant is within
     * [LAST_LEAD], the alarm steps halfway toward it so the final wake starts close to the target instant.
     */
    internal fun approach(instant: Double, now: Double): Double =
        if (instant - now > LAST_LEAD) now + (instant - now) / 2 else instant

    /**
     * Deliver [views] (built by [buildViews]) for placement [id], falling back to an account-free unavailable view
     * whenever inflation fails, exceeds the binder/bitmap budget, races a store-revision change, or throws on IPC.
     */
    internal fun deliverPlacement(
        context: Context,
        manager: AppWidgetManager,
        id: Int,
        links: Links,
        expectedStoreGeneration: String?,
        buildViews: () -> RemoteViews?,
    ): Boolean {
        val views = try {
            buildViews()
        } catch (e: Throwable) {
            Log.w(TAG, "widget #$id: inflate: $e")
            null
        }
        if (views == null ||
            Store.isStoreGenerationPending(expectedStoreGeneration) ||
            Store.storeGeneration(context) != expectedStoreGeneration
        ) {
            runCatching { manager.updateAppWidget(id, Inflater.unavailable(context, links.open())) }
            return false
        }
        return try {
            manager.updateAppWidget(id, views)
            true
        } catch (e: RuntimeException) {
            Log.w(TAG, "widget #$id: updateAppWidget: $e")
            runCatching { manager.updateAppWidget(id, Inflater.unavailable(context, links.open())) }
            false
        }
    }

    /** Render placement [id] from [timeline]'s current entry (the plan's baked preview without one); returns when the
     * render next changes by itself (a countdown's instant), or null. */
    private fun render(
        context: Context,
        manager: AppWidgetManager,
        kind: String,
        provider: String,
        id: Int,
        canonicalConfig: String?,
        initialGen: Store.DeliveredGeneration?,
        timeline: Timeline?,
        expectedStoreGeneration: String?,
        now: Double,
    ): Double? {
        val sizes = sizes(manager, id)
        val links = links(context, kind, provider, id)
        var props = timeline?.current(now)?.props
        val flat = FloatArray(sizes.size * 2) { i ->
            maxOf(0f, (if (i % 2 == 0) sizes[i / 2].width else sizes[i / 2].height) - 2 * INSET)
        }
        var gen = initialGen
        var answerStr = Native.render(
            dir(context),
            kind.toByteArray(),
            props?.toByteArray(),
            canonicalConfig?.toByteArray(),
            gen?.base?.absolutePath?.toByteArray(),
            gen?.rel?.toByteArray(),
            flat,
            now,
            context.resources.configuration.fontScale,
        ).decodeToString()
        if (gen != null && isDeliveredCohortUnavailable(answerStr)) {
            // Discard delivered props on embedded fallback so a shape mismatch never fails the fallback render.
            gen = null
            props = null
            answerStr = Native.render(
                dir(context),
                kind.toByteArray(),
                null,
                canonicalConfig?.toByteArray(),
                null,
                null,
                flat,
                now,
                context.resources.configuration.fontScale,
            ).decodeToString()
        }
        val answer = JSONObject(answerStr)
        if (answer.has("error")) {
            Log.w(TAG, "widget $kind: render: ${answer.getString("error")}")
            runCatching { manager.updateAppWidget(id, Inflater.unavailable(context, links.open())) }
            return null
        }
        val rendered = answer.getJSONArray("sizes")
        val isPreview = props == null
        val appId = if (isPreview) null else answer.optString("appId").ifEmpty { null }
        val elapsed = SystemClock.elapsedRealtime()
        val roots = List(rendered.length()) { i -> Node.parse(rendered.getJSONObject(i).getJSONObject("root")) }
        val next = roots.mapNotNull { changes(it, now) }.minOrNull()
        val keyguard = isKeyguard(manager, id)
        val assetRoots = gen?.let { listOf(it.dir) } ?: emptyList()
        val delivered = deliverPlacement(context, manager, id, links, expectedStoreGeneration) {
            inflateWithinBudget(
                context, links, now, elapsed, appId, sizes, roots,
                assetRoots = assetRoots, keyguard = keyguard,
                allowAppStorage = !isPreview,
                confinedReader = nativeConfinedReader,
                otaAssetReader = nativeOtaAssetReader(gen),
            ) ?: run {
                Log.w(TAG, "widget $kind: views stayed past $MAX_BYTES bytes even at minimum bitmap scale")
                null
            }
        }
        return if (delivered) next else null
    }

    /** Conservative bitmap memory ceiling across all size variants in one update (below AppWidgetService's 6*W*H cap). */
    internal fun maxBitmapMemoryBytes(context: Context): Long {
        val dm = context.resources.displayMetrics
        val displayCap = 4L * dm.widthPixels.toLong() * dm.heightPixels.toLong()
        return minOf(displayCap, MAX_BITMAP_MEMORY_BYTES).coerceAtLeast(MIN_BITMAP_MEMORY_BYTES)
    }

    /** Inflate all size variants, stepping bitmap scale down if the combined parcel or total bitmap memory exceeds limits. */
    internal fun inflateWithinBudget(
        context: Context,
        links: Links,
        now: Double,
        elapsed: Long,
        appId: String?,
        sizes: List<SizeF>,
        roots: List<Node>,
        maxBytes: Int = MAX_BYTES,
        maxBitmapBytes: Long = maxBitmapMemoryBytes(context),
        assetRoots: List<File> = emptyList(),
        keyguard: Boolean = false,
        allowAppStorage: Boolean = true,
        confinedReader: (File, List<String>) -> ByteArray? = WidgetAssets::readConfinedJvm,
        otaAssetReader: (File, String) -> ByteArray? = { _, _ -> null },
    ): RemoteViews? {
        val density = context.resources.displayMetrics.density
        val start = density.coerceAtMost(3f)
        val scales = buildList {
            add(start)
            for (step in floatArrayOf(2f, 1.5f, 1f, 0.75f, 0.5f)) {
                if (step < start - 0.05f) add(step)
            }
        }
        for (scale in scales) {
            val budget = Painter.Budget(maxBitmapBytes)
            val variants = LinkedHashMap<SizeF, RemoteViews>()
            for (i in roots.indices) {
                variants[sizes[i]] = Inflater(
                    context, links, now, elapsed,
                    bitmapScale = scale, appId = appId, assetRoots = assetRoots, bitmapBudget = budget,
                    keyguard = keyguard, allowAppStorage = allowAppStorage,
                    confinedReader = confinedReader, otaAssetReader = otaAssetReader,
                ).widget(roots[i], INSET)
                if (budget.overflowed) break
            }
            if (!budget.overflowed && variants.size == roots.size) {
                val views = if (variants.size == 1) variants.values.first() else RemoteViews(variants)
                if (budget.totalBytes <= maxBitmapBytes && parcelBytes(views) <= maxBytes) return views
            }
            budget.recycleAll()
        }
        return null
    }

    internal fun parcelBytes(views: RemoteViews): Int =
        Parcel.obtain().let { p -> views.writeToParcel(p, 0); p.dataSize().also { p.recycle() } }

    /** The earliest instant a countdown, relative time, or interval progress in [node] changes by itself (D6). */
    internal fun changes(node: Node, now: Double, inComposite: Boolean = false, depth: Int = 0): Double? {
        val composite = inComposite || node.clipPath != null || (node.clip && !node.hasUniformRoundCorners()) ||
            node.opacity < 1f || (depth >= Inflater.MAX_DEPTH && (node.clip || node.href != null))
        val nextDepth = when {
            depth == 0 -> if (node.clip) 2 else 1
            node.clip || node.href != null -> depth + 1
            else -> depth
        }
        val intervalNext = node.progress?.let { p ->
            val start = p.start
            val end = p.end
            if (start != null && end != null && end > start && end > now) {
                if (now < start) start
                else minOf(end, now + maxOf(30_000.0, (end - start) / 20.0))
            } else null
        }
        val timeNext = node.time?.let { t ->
            when {
                t.format == "countdown" && t.datetime > now ->
                    if (composite) minOf(t.datetime, now + 60_000.0) else t.datetime
                t.format == "timer" && composite -> now + 60_000.0
                t.format == "relative" -> now + 60_000.0
                else -> null
            }
        }
        return listOfNotNull(
            timeNext,
            intervalNext,
            node.children.mapNotNull { changes(it, now, composite, nextDepth) }.minOrNull(),
        ).minOrNull()
    }

    private fun isKeyguard(manager: AppWidgetManager, id: Int): Boolean {
        val category = manager.getAppWidgetOptions(id).getInt(
            AppWidgetManager.OPTION_APPWIDGET_HOST_CATEGORY,
            AppWidgetProviderInfo.WIDGET_CATEGORY_HOME_SCREEN,
        )
        return (category and AppWidgetProviderInfo.WIDGET_CATEGORY_KEYGUARD) != 0
    }

    /** The placement's sizes in dp (`OPTION_APPWIDGET_SIZES`, else the portrait and landscape sizes), at most 16. */
    private fun sizes(manager: AppWidgetManager, id: Int): List<SizeF> {
        val options = manager.getAppWidgetOptions(id)
        @Suppress("DEPRECATION")
        val listed = options.getParcelableArrayList<SizeF>(AppWidgetManager.OPTION_APPWIDGET_SIZES).orEmpty()
        if (listed.isNotEmpty()) return listed.distinct().take(16)
        val minW = options.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH)
        val maxW = options.getInt(AppWidgetManager.OPTION_APPWIDGET_MAX_WIDTH)
        val minH = options.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_HEIGHT)
        val maxH = options.getInt(AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT)
        if (minW == 0 || minH == 0) return listOf(SizeF(110f, 110f))
        return listOf(SizeF(minW.toFloat(), maxH.toFloat()), SizeF(maxW.toFloat(), minH.toFloat())).distinct()
    }

    /** A placement's taps (D6): built-in widget actions or app links, each uniquely identified so PendingIntents never collide. */
    internal fun links(context: Context, kind: String, provider: String, id: Int): Links = object : Links {
        private fun activity(data: Uri?, identifier: String): PendingIntent {
            val intent = Intent(Intent.ACTION_VIEW)
                .setClassName(context, "dev.exact.app.MainActivity")
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
                .setIdentifier(identifier)
            if (data != null) intent.data = data else intent.action = Intent.ACTION_MAIN
            return PendingIntent.getActivity(context, 0, intent, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        }

        override fun open() = activity(null, "exact-widget:$kind:$id:open")

        override fun link(href: String, index: Int): PendingIntent = when (href) {
            "exact-widget:refresh" -> {
                val intent = Intent(Provider.ACTION_FORCE_REFRESH)
                    .setClassName(context, provider)
                    .putExtra(AppWidgetManager.EXTRA_APPWIDGET_IDS, intArrayOf(id))
                    .setIdentifier("exact-widget:$kind:$id:$index:refresh")
                PendingIntent.getBroadcast(context, 0, intent, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
            }
            "exact-widget:configure" -> {
                val intent = Intent(context, Configure::class.java)
                    .putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id)
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    .setIdentifier("exact-widget:$kind:$id:$index:configure")
                PendingIntent.getActivity(context, 0, intent, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
            }
            else -> activity(Uri.parse(href), "exact-widget:$kind:$id:$index:$href")
        }
    }

    private fun alarmIntent(context: Context, kind: String, provider: String): PendingIntent {
        val intent = Intent(Provider.ACTION_TICK)
            .setClassName(context, provider)
            .setData(Uri.parse("exact-widget:$kind"))
        return PendingIntent.getBroadcast(context, 0, intent, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
    }

    private fun previewRetryIntent(context: Context, kind: String, provider: String): PendingIntent {
        val intent = Intent(Provider.ACTION_REFRESH_PREVIEWS)
            .setClassName(context, provider)
            .setData(Uri.parse("exact-widget-preview:$kind"))
        return PendingIntent.getBroadcast(context, 0, intent, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
    }

    internal fun schedulePreviewRetry(context: Context, kind: String, atMs: Long) {
        val provider = providerOf(context, kind) ?: return
        val alarms = context.getSystemService(AlarmManager::class.java) ?: return
        alarms.set(AlarmManager.RTC, atMs, previewRetryIntent(context, kind, provider))
    }

    internal fun cancelPreviewRetry(context: Context, kind: String) {
        val provider = providerOf(context, kind) ?: return
        val alarms = context.getSystemService(AlarmManager::class.java) ?: return
        alarms.cancel(previewRetryIntent(context, kind, provider))
    }

    /** One alarm per kind, at the earliest render or refresh due; cancels when no finite wake is needed. */
    internal fun alarm(context: Context, kind: String, at: Double) {
        val provider = providerOf(context, kind) ?: return
        val alarms = context.getSystemService(AlarmManager::class.java) ?: return
        val pending = alarmIntent(context, kind, provider)
        if (!at.isFinite() || at <= 0.0) {
            alarms.cancel(pending)
            return
        }
        alarms.set(AlarmManager.RTC, at.toLong(), pending)
    }

    /** Cancel any scheduled tick alarm for [kind]. */
    fun cancelAlarm(context: Context, kind: String) {
        val provider = providerOf(context, kind) ?: return
        val alarms = context.getSystemService(AlarmManager::class.java) ?: return
        alarms.cancel(alarmIntent(context, kind, provider))
    }

    /** The provider class of [kind], as the app's manifest names it (`dev.exact.widget.kind` meta-data). */
    fun providerOf(context: Context, kind: String): String? =
        AppWidgetManager.getInstance(context).getInstalledProvidersForPackage(context.packageName, null)
            .firstOrNull { Provider.kindOf(context, it.provider.className) == kind }?.provider?.className

    private fun dir(context: Context): ByteArray {
        if (envConfigured.compareAndSet(false, true)) {
            android.system.Os.setenv("XDG_CACHE_HOME", context.cacheDir.absolutePath, true)
            android.system.Os.setenv("EXACT_PACKAGE", context.packageName, true)
            Native.assets(context.assets)
        }
        return context.filesDir.absolutePath.toByteArray()
    }

    /** Half the binder's 1 MB transaction (D2). */
    private const val MAX_BYTES = 500_000
    private const val MAX_BITMAP_MEMORY_BYTES = 6L * 1024L * 1024L
    private const val MIN_BITMAP_MEMORY_BYTES = 1024L * 1024L
    private const val PREVIEW_BUDGET_MARGIN_MS = 1_500L
    private const val PREVIEW_DEFER_MS = 5_000L
    private const val PREVIEW_REARM_MS = 30_000L
    internal const val PREVIEW_COOLDOWN_MS = 15L * 60L * 1000L
    internal const val PREVIEW_HOME = "home"
    internal const val PREVIEW_KEYGUARD = "keyguard"
}

/**
 * Per-configuration timeline cache, store-revision tracker, delivered OTA generation pointer, preview rate-limit
 * stamp, placement instants, and placement configurations under `noBackupFilesDir/exact-widgets`.
 *
 * Each kind retains at most [MAX_CONFIGS] configuration timelines (matching Apple's `WidgetTimelineCache`), and
 * immediately expires any timeline written before the latest store revision so account changes never linger.
 */
internal class Store(private val context: Context, private val kind: String) {
    private val timelinesDir = File(root(context), "timelines/${kindSlug(kind)}").apply { mkdirs() }

    private fun file(configKey: String) = File(timelinesDir, "$configKey.json")

    fun delete(configKey: String) {
        file(configKey).delete()
    }

    private fun read(configKey: String, expectedGenKey: String, storeGen: String?): JSONObject? {
        if (isStoreGenerationPending(storeGen)) return null
        val target = file(configKey)
        val obj = runCatching { JSONObject(target.readText()) }.getOrNull() ?: return null
        if (obj.optString("cohort") != cohort(context) || obj.optString("generation") != expectedGenKey) {
            target.delete()
            return null
        }
        if (!obj.has("storeGeneration") || obj.isNull("storeGeneration") || obj.optString("storeGeneration") != storeGen) {
            // Delete on any mismatch so a reset/deleted marker can never resurrect an older account's timeline.
            target.delete()
            return null
        }
        return obj
    }

    fun timeline(configKey: String, expectedGenKey: String, storeGen: String?): Timeline? =
        read(configKey, expectedGenKey, storeGen)
            ?.optJSONArray("timeline")
            ?.let { runCatching { Timeline.admit(it.toString()) }.getOrNull() }

    fun due(configKey: String, expectedGenKey: String, storeGen: String?): Double =
        read(configKey, expectedGenKey, storeGen)?.optDouble("due", 0.0) ?: 0.0

    fun isEmptyTimeline(configKey: String, expectedGenKey: String, storeGen: String?): Boolean =
        read(configKey, expectedGenKey, storeGen)?.optBoolean("empty", false) == true

    fun keep(configKey: String, expectedGenKey: String, storeGen: String, timeline: Timeline, due: Double) {
        if (isStoreGenerationPending(storeGen)) return
        val payload = JSONObject()
            .put("cohort", cohort(context))
            .put("generation", expectedGenKey)
            .put("storeGeneration", storeGen)
            .put("savedAt", System.currentTimeMillis())
            .put("due", due)
            .put("timeline", JSONArray(timeline.json()))
        writeAtomic(file(configKey), payload.toString())
        evictOldest(keepName = "$configKey.json")
    }

    fun retry(configKey: String, expectedGenKey: String, storeGen: String?, due: Double, emptyTimeline: Boolean = false) {
        if (isStoreGenerationPending(storeGen)) return
        val existing = if (emptyTimeline) {
            JSONObject()
                .put("cohort", cohort(context))
                .put("generation", expectedGenKey)
                .put("storeGeneration", storeGen)
                .put("empty", true)
        } else {
            read(configKey, expectedGenKey, storeGen)
                ?: JSONObject()
                    .put("cohort", cohort(context))
                    .put("generation", expectedGenKey)
                    .put("storeGeneration", storeGen)
        }
        existing.put("savedAt", System.currentTimeMillis()).put("due", due)
        writeAtomic(file(configKey), existing.toString())
        evictOldest(keepName = "$configKey.json")
    }

    private fun hasCachedTimeline(f: File): Boolean =
        runCatching { JSONObject(f.readText()).optJSONArray("timeline") != null }.getOrDefault(false)

    private fun evictOldest(keepName: String) {
        val files = timelinesDir.listFiles { f -> f.isFile && f.name.endsWith(".json") && !f.name.startsWith(".") }
            ?: return
        if (files.size <= MAX_CONFIGS) return
        // Always evict retry-only stubs before valid cached offline timelines, oldest first within each group.
        val ordered = files.filter { it.name != keepName }
            .sortedWith(compareBy<File>({ hasCachedTimeline(it) }, { it.lastModified() }))
        for (old in ordered.take(files.size - MAX_CONFIGS)) old.delete()
    }

    /** A delivered OTA generation location confined to `noBackupFilesDir`, passed to Rust as `(base, rel)` so Rust
     * walks every directory beneath [base] with `openat(..., O_NOFOLLOW)`. */
    data class DeliveredGeneration(val base: File, val rel: String) {
        val dir: File get() = File(base, rel)
    }

    companion object {
        /** Maximum distinct configurations cached per widget kind (matching Apple's WidgetTimelineCache.kept). */
        const val MAX_CONFIGS = 8
        private const val TAG = "exact-widgets"
        private const val STORE_GEN_FILE = "store-generation"
        private const val DRAIN_PENDING_FILE = "store-drain-pending"

        internal fun root(context: Context) = File(context.noBackupFilesDir, "exact-widgets").apply { mkdirs() }

        fun cohort(context: Context): String {
            val info = context.packageManager.getPackageInfo(context.packageName, 0)
            return "${info.longVersionCode}-${info.lastUpdateTime}"
        }

        fun isStoreGenerationPending(gen: String?): Boolean = gen == null

        /**
         * Current non-repeating store revision token written by the app:
         * - `null` if a stop-time drain is pending (`store-drain-pending` exists) or `store-generation` is corrupt/blank;
         * - `""` if no store mutation has ever been recorded;
         * - opaque unique token otherwise.
         */
        fun storeGeneration(context: Context): String? {
            val dir = root(context)
            if (File(dir, DRAIN_PENDING_FILE).exists()) return null
            val file = File(dir, STORE_GEN_FILE)
            if (!file.exists()) return ""
            return runCatching { file.readText().trim().takeIf { it.isNotEmpty() } }.getOrNull()
        }

        private fun isSha256Hex(s: String): Boolean =
            s.length == 64 && s.all { it in '0'..'9' || it in 'a'..'f' }

        /** Verified delivered OTA generation location if published by this exact APK cohort and confined to
         * `noBackupFilesDir` (`.../entries/<64-hex>/assets`), checking every raw path component for symlinks. */
        fun deliveredGeneration(context: Context): DeliveredGeneration? {
            val file = File(root(context), "generation.json")
            if (!file.exists()) return null
            val obj = runCatching { JSONObject(file.readText()) }.getOrNull() ?: return null
            if (obj.optString("apk") != cohort(context)) return null
            val rawDir = obj.optString("dir").takeIf { it.isNotEmpty() } ?: return null
            val rawBase = context.noBackupFilesDir.toPath()
            val canonBase = runCatching { context.noBackupFilesDir.canonicalFile.toPath() }.getOrNull() ?: return null
            val rawPath = runCatching { File(rawDir).toPath() }.getOrNull() ?: return null
            if (!rawPath.isAbsolute) return null
            for (i in 0 until rawPath.nameCount) {
                val seg = rawPath.getName(i).toString()
                if (seg == "." || seg == ".." || seg == ".exact-staging") return null
            }
            val relPath = when {
                rawPath.startsWith(canonBase) -> canonBase.relativize(rawPath)
                rawPath.startsWith(rawBase) -> rawBase.relativize(rawPath)
                else -> return null
            }
            if (relPath.nameCount < 3) return null
            val segs = ArrayList<String>(relPath.nameCount)
            var walk = canonBase
            for (i in 0 until relPath.nameCount) {
                val seg = relPath.getName(i).toString()
                if (seg.isEmpty() || seg == "." || seg == ".." || seg == ".exact-staging") return null
                segs.add(seg)
                walk = walk.resolve(seg)
                if (runCatching { java.nio.file.Files.isSymbolicLink(walk) }.getOrDefault(true)) return null
            }
            val n = segs.size
            if (segs[n - 3] != "entries" || !isSha256Hex(segs[n - 2]) || segs[n - 1] != "assets") return null
            if (!java.nio.file.Files.isDirectory(walk, java.nio.file.LinkOption.NOFOLLOW_LINKS)) return null
            val resolved = runCatching { walk.toFile().canonicalFile }.getOrNull() ?: return null
            if (resolved.toPath() != walk) return null
            return DeliveredGeneration(canonBase.toFile(), segs.joinToString("/"))
        }

        fun generationKey(gen: DeliveredGeneration?): String =
            if (gen == null) "embedded" else "gen-${sha256(gen.rel)}"

        fun configKey(canonicalConfig: String?): String =
            if (canonicalConfig == null) "default" else sha256(canonicalConfig)

        /** Bounded filename-safe slug for [kind], matching `host/android/app/build.gradle.kts`. */
        internal fun kindSlug(kind: String): String {
            val bytes = kind.toByteArray(Charsets.UTF_8)
            return if (bytes.size <= 48) {
                bytes.joinToString("") { "%02x".format(it) }
            } else {
                "h" + MessageDigest.getInstance("SHA-256").digest(bytes).take(16).joinToString("") { "%02x".format(it) }
            }
        }

        fun previewStamp(context: Context, kind: String, category: String): String? =
            runCatching { File(root(context), "preview-$category-${kindSlug(kind)}.txt").readText() }.getOrNull()

        fun recordPreviewStamp(context: Context, kind: String, category: String, stamp: String) {
            writeAtomic(File(root(context), "preview-$category-${kindSlug(kind)}.txt"), stamp)
        }

        fun previewCooldownUntil(context: Context, kind: String): Long =
            runCatching { File(root(context), "preview-cooldown-${kindSlug(kind)}.txt").readText().trim().toLong() }.getOrDefault(0L)

        fun hasPendingPreviewRetry(context: Context, kind: String): Boolean =
            File(root(context), "preview-cooldown-${kindSlug(kind)}.txt").isFile

        fun recordPreviewCooldown(context: Context, kind: String, untilMs: Long) =
            writeAtomic(File(root(context), "preview-cooldown-${kindSlug(kind)}.txt"), untilMs.toString())

        fun clearPreviewCooldown(context: Context, kind: String) {
            File(root(context), "preview-cooldown-${kindSlug(kind)}.txt").delete()
        }

        fun clearKind(context: Context, kind: String) {
            File(root(context), "timelines/${kindSlug(kind)}").deleteRecursively()
        }

        private fun configurationFile(dir: File, id: Int) = File(dir, "configuration-$id.json")

        private fun configurationFile(context: Context, id: Int) = configurationFile(root(context), id)

        private fun instantFile(dir: File, id: Int) = File(dir, "instant-$id.txt")

        private fun instantFile(context: Context, id: Int) = instantFile(root(context), id)

        fun configuration(context: Context, id: Int): String? = runCatching { configurationFile(context, id).readText() }.getOrNull()

        fun configure(context: Context, id: Int, choices: JSONObject): Boolean =
            writeAtomic(configurationFile(context, id), choices.toString())

        fun instant(context: Context, id: Int): Double? =
            runCatching { instantFile(context, id).readText().trim().toDouble() }.getOrNull()?.takeIf { it.isFinite() }

        fun saveInstant(context: Context, id: Int, instant: Double?) {
            val f = instantFile(context, id)
            if (instant == null || !instant.isFinite()) f.delete() else writeAtomic(f, instant.toString())
        }

        fun forget(context: Context, id: Int) {
            configurationFile(context, id).delete()
            instantFile(context, id).delete()
        }

        /** Remap restored configurations and persisted countdown instants in parallel through temporary files so
         * overlapping shifts and cycles never clobber a source waiting to move. */
        fun move(context: Context, old: IntArray, new: IntArray) {
            val pairs = old.zip(new)
            if (pairs.isEmpty()) return
            val dir = root(context)
            moveSeries(dir, "configuration-", ".json", pairs)
            moveSeries(dir, "instant-", ".txt", pairs)
        }

        private fun moveSeries(dir: File, prefix: String, suffix: String, pairs: List<Pair<Int, Int>>) {
            val token = java.util.UUID.randomUUID().toString()
            val staged = ArrayList<Pair<File, Int>>()
            val clear = ArrayList<Int>()
            val keep = HashSet<Int>()
            for ((index, pair) in pairs.withIndex()) {
                val (from, to) = pair
                if (from == to) {
                    keep += to
                    continue
                }
                val temp = File(dir, ".${prefix}restore-$token-$index.tmp")
                if (File(dir, "$prefix$from$suffix").renameTo(temp)) {
                    staged += temp to to
                } else {
                    clear += to
                }
            }
            val targets = staged.map { it.second }.toSet()
            for (to in clear) {
                if (to !in targets && to !in keep) File(dir, "$prefix$to$suffix").delete()
            }
            for ((temp, to) in staged) {
                val target = File(dir, "$prefix$to$suffix")
                if (!temp.renameTo(target)) {
                    target.delete()
                    if (!temp.renameTo(target)) temp.delete()
                }
            }
        }

        private fun writeAtomic(target: File, text: String): Boolean {
            var temp: File? = null
            return runCatching {
                val parent = target.parentFile
                if (parent != null && !parent.isDirectory && !parent.mkdirs()) return false
                val tmp = File(parent, ".${target.name}.${System.nanoTime()}.tmp")
                temp = tmp
                tmp.writeText(text)
                if (!tmp.renameTo(target)) {
                    target.delete()
                    if (!tmp.renameTo(target)) {
                        tmp.delete()
                        return false
                    }
                }
                true
            }.getOrElse { e ->
                Log.w(TAG, "writeAtomic(${target.name}): $e")
                runCatching { temp?.delete() }
                false
            }
        }

        private fun sha256(text: String): String =
            MessageDigest.getInstance("SHA-256").digest(text.toByteArray(Charsets.UTF_8))
                .joinToString("") { "%02x".format(it) }
    }
}
