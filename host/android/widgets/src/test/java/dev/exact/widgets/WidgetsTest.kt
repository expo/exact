package dev.exact.widgets

import android.app.AlarmManager
import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProviderInfo
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.ActivityInfo
import android.graphics.Bitmap
import android.graphics.Color as AndroidColor
import android.os.Bundle
import android.util.SizeF
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.RadioButton
import android.widget.RemoteViews
import android.widget.TextView
import java.io.File
import java.nio.file.Files
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class WidgetsTest {
    private val context: Context = RuntimeEnvironment.getApplication()
    private val storeDir = File(context.noBackupFilesDir, "exact-widgets")

    @After
    fun tearDown() {
        Row.testRows = null
        File(context.filesDir, "exact-content-index.json").delete()
        storeDir.deleteRecursively()
    }

    @Test
    fun a_far_countdown_is_approached_by_halves_and_a_near_one_alarmed_at_its_instant() {
        val instant = 15 * 60_000.0
        // Each alarm runs on time, or as late as Android allows an inexact one: three quarters of its lead.
        for (late in listOf(0.0, 0.75)) {
            var now = 0.0
            var wakes = 0
            while (true) {
                val at = Widgets.approach(instant, now)
                if (at == instant) break
                now = at + late * (at - now)
                assertTrue("still before the instant", now < instant)
                wakes++
            }
            assertTrue("the last alarm's lead is a minute or less", instant - now <= 60_000.0)
            assertTrue("$wakes wakes", wakes in 1..4)
        }
        assertEquals(instant, Widgets.approach(instant, instant - 30_000.0), 0.0)
        assertEquals(Double.POSITIVE_INFINITY, Widgets.approach(Double.POSITIVE_INFINITY, 0.0), 0.0)
    }

    @Test
    fun restore_remaps_overlapping_shifts_cycles_and_unconfigured_slots_in_parallel() {
        val provider = Provider()

        // Overlapping shift: [2, 3] -> [3, 4] must not overwrite 3 or chain 2 into 4.
        Store.configure(context, 2, JSONObject("""{"station":"Palo Alto"}"""))
        Store.configure(context, 3, JSONObject("""{"station":"San Jose"}"""))
        provider.onRestored(context, intArrayOf(2, 3), intArrayOf(3, 4))
        assertNull(Store.configuration(context, 2))
        assertEquals("""{"station":"Palo Alto"}""", Store.configuration(context, 3))
        assertEquals("""{"station":"San Jose"}""", Store.configuration(context, 4))
        assertTrue(storeDir.listFiles().orEmpty().none { it.name.endsWith(".tmp") })

        // Cycle: [3, 4] -> [4, 3] swaps configurations without clobbering either side.
        provider.onRestored(context, intArrayOf(3, 4), intArrayOf(4, 3))
        assertEquals("""{"station":"San Jose"}""", Store.configuration(context, 3))
        assertEquals("""{"station":"Palo Alto"}""", Store.configuration(context, 4))

        // Unconfigured source in an overlapping shift clears any stale file at its target and never chains.
        storeDir.deleteRecursively()
        Store.configure(context, 2, JSONObject("""{"station":"Sunnyvale"}"""))
        Store.configure(context, 4, JSONObject("""{"station":"Stale"}"""))
        provider.onRestored(context, intArrayOf(2, 3), intArrayOf(3, 4))
        assertNull(Store.configuration(context, 2))
        assertEquals("""{"station":"Sunnyvale"}""", Store.configuration(context, 3))
        assertNull(Store.configuration(context, 4))

        // Three-cycle with an unconfigured slot and a preserved identity entry.
        storeDir.deleteRecursively()
        Store.configure(context, 1, JSONObject("""{"station":"A"}"""))
        Store.configure(context, 3, JSONObject("""{"station":"C"}"""))
        Store.configure(context, 9, JSONObject("""{"station":"Keep"}"""))
        provider.onRestored(context, intArrayOf(1, 2, 3, 9), intArrayOf(2, 3, 1, 9))
        assertEquals("""{"station":"C"}""", Store.configuration(context, 1))
        assertEquals("""{"station":"A"}""", Store.configuration(context, 2))
        assertNull(Store.configuration(context, 3))
        assertEquals("""{"station":"Keep"}""", Store.configuration(context, 9))
        assertTrue(storeDir.listFiles().orEmpty().none { it.name.endsWith(".tmp") })
    }

    @Test
    fun changes_schedules_wakes_for_interval_progress() {
        val node = Node.parse(JSONObject("""{"x":0,"y":0,"w":120,"h":12,"progress":{
            "value":0,"max":1,"start":100000,"end":1100000,"color":{"m":0,"a":100}}}"""))
        // Before start: wakes right at start.
        assertEquals(100_000.0, Widgets.changes(node, 50_000.0)!!, 0.0)
        // Mid-interval (1000s span => 50s step): wakes 50s ahead.
        assertEquals(250_000.0, Widgets.changes(node, 200_000.0)!!, 0.0)
        // Near end: clamps to exact end instant.
        assertEquals(1_100_000.0, Widgets.changes(node, 1_080_000.0)!!, 0.0)
        // Past end: no further alarms.
        assertNull(Widgets.changes(node, 1_200_000.0))
    }

    @Test
    fun inflate_within_budget_steps_down_bitmap_scale_when_parcel_exceeds_limit() {
        val links = object : Links {
            private fun intent(code: Int) = PendingIntent.getActivity(context, code, Intent(Intent.ACTION_MAIN), PendingIntent.FLAG_IMMUTABLE)
            override fun open() = intent(0)
            override fun link(href: String, index: Int) = intent(1 + index)
        }
        val grad = """{"kind":"linear","x0":0,"y0":0,"x1":200,"y1":200,"repeat":false,"stops":[
            {"at":0,"color":{"l":-16776961,"d":-16776961}},{"at":1,"color":{"l":-65536,"d":-65536}}]}"""
        val root = Node.parse(JSONObject("""{"x":0,"y":0,"w":200,"h":200,"gradients":[$grad]}"""))
        val full = Inflater(context, links, 0.0, 0L, bitmapScale = 2f).widget(root, Widgets.INSET)
        val fullBytes = Widgets.parcelBytes(full)
        val small = Inflater(context, links, 0.0, 0L, bitmapScale = 0.5f).widget(root, Widgets.INSET)
        val smallBytes = Widgets.parcelBytes(small)
        assertTrue("smaller scale reduces parcel ($smallBytes < $fullBytes)", smallBytes < fullBytes)
        val fitted = Widgets.inflateWithinBudget(
            context, links, 0.0, 0L, null, listOf(SizeF(232f, 232f)), listOf(root), maxBytes = smallBytes + 128,
        )
        assertNotNull(fitted)
        assertTrue(Widgets.parcelBytes(fitted!!) <= smallBytes + 128)

        // Multi-size bitmap budget shares one byte cap across all variants even when parcel bytes are huge-limit.
        val multiSizes = listOf(SizeF(232f, 232f), SizeF(332f, 232f), SizeF(232f, 332f))
        val multiRoots = List(3) { root }
        val bounded = Widgets.inflateWithinBudget(
            context, links, 0.0, 0L, null, multiSizes, multiRoots, maxBytes = Int.MAX_VALUE, maxBitmapBytes = 160_000L,
        )
        assertNotNull(bounded)
    }

    @Test
    fun store_caches_timelines_per_config_evicts_past_eight_and_expires_on_store_write() {
        val store = Store(context, "next-trains")
        val genKey = Store.generationKey(null)
        val t1 = Timeline.admit("""[{"date":1000,"props":{"s":"a"}}]""")
        val t2 = Timeline.admit("""[{"date":2000,"props":{"s":"b"}}]""")

        val k1 = Store.configKey("""{"station":"SF"}""")
        val k2 = Store.configKey("""{"station":"SJ"}""")
        store.keep(k1, genKey, "", t1, 10_000.0)
        store.keep(k2, genKey, "", t2, 20_000.0)
        assertEquals("a", JSONObject(store.timeline(k1, genKey, "")!!.current(1000.0).props).getString("s"))
        assertEquals("b", JSONObject(store.timeline(k2, genKey, "")!!.current(2000.0).props).getString("s"))

        // Advancing store-generation immediately expires and deletes older timelines.
        File(storeDir, "store-generation").writeText("rev-1")
        assertEquals("rev-1", Store.storeGeneration(context))
        assertNull(store.timeline(k1, genKey, "rev-1"))
        assertNull(store.timeline(k2, genKey, "rev-1"))

        // Blank/corrupt store-generation or pending drain marker returns null and refuses cached reuse.
        store.keep(k1, genKey, "rev-1", t1, 10_000.0)
        File(storeDir, "store-generation").writeText("   ")
        assertNull(Store.storeGeneration(context))
        assertNull(store.timeline(k1, genKey, null))

        File(storeDir, "store-generation").writeText("rev-1")
        File(storeDir, "store-drain-pending").writeText("tok-1")
        assertNull(Store.storeGeneration(context))
        File(storeDir, "store-drain-pending").delete()

        // Bounded LRU eviction: storing 10 distinct configs retains at most MAX_CONFIGS (8).
        File(storeDir, "store-generation").writeText("rev-2")
        for (i in 0 until 10) {
            val k = Store.configKey("""{"slot":$i}""")
            store.keep(k, genKey, "rev-2", Timeline.admit("""[{"date":${1000 + i},"props":{"i":$i}}]"""), 50_000.0)
        }
        val kept = (0 until 10).count { i -> store.timeline(Store.configKey("""{"slot":$i}"""), genKey, "rev-2") != null }
        assertEquals(Store.MAX_CONFIGS, kept)
        // Multiple failure-only retry stubs must be evicted before any valid cached offline timeline.
        for (j in 90 until 95) {
            store.retry(Store.configKey("""{"slot":$j}"""), genKey, "rev-2", 60_000.0)
        }
        store.keep(Store.configKey("""{"slot":100}"""), genKey, "rev-2", Timeline.admit("""[{"date":2000,"props":{"i":100}}]"""), 50_000.0)
        assertNotNull(store.timeline(Store.configKey("""{"slot":9}"""), genKey, "rev-2"))

        // Changing generation to a different token deletes the mismatched entry so it cannot resurrect later.
        assertNull(store.timeline(Store.configKey("""{"slot":9}"""), genKey, "rev-1"))
        assertNull(store.timeline(Store.configKey("""{"slot":9}"""), genKey, "rev-2"))
    }

    @Test
    fun delivered_generation_requires_matching_apk_cohort_and_no_backup_confinement() {
        val outsideDir = File(context.cacheDir, "ota-gen-outside/entries/${"a".repeat(64)}/assets").apply { mkdirs() }
        val sha = "b".repeat(64)
        val genDir = File(context.noBackupFilesDir, "exact-update/app/entries/$sha/assets").apply { mkdirs() }
        try {
            val genFile = File(storeDir, "generation.json").apply { parentFile?.mkdirs() }
            genFile.writeText(JSONObject().put("dir", genDir.absolutePath).put("apk", "stale-apk").toString())
            assertNull(Store.deliveredGeneration(context))

            // Directory outside noBackupFilesDir must be rejected even with matching cohort.
            genFile.writeText(JSONObject().put("dir", outsideDir.absolutePath).put("apk", Store.cohort(context)).toString())
            assertNull(Store.deliveredGeneration(context))

            genFile.writeText(JSONObject().put("dir", genDir.absolutePath).put("apk", Store.cohort(context)).toString())
            val delivered = Store.deliveredGeneration(context)
            assertNotNull(delivered)
            assertEquals(genDir.canonicalPath, delivered!!.dir.canonicalPath)
            assertEquals("exact-update/app/entries/$sha/assets", delivered.rel)

            genDir.deleteRecursively()
            assertNull(Store.deliveredGeneration(context))
        } finally {
            File(context.cacheDir, "ota-gen-outside").deleteRecursively()
            File(context.noBackupFilesDir, "exact-update").deleteRecursively()
        }
    }

    @Test
    fun links_assign_unique_identifiers_and_dispatch_refresh_and_configure_actions() {
        val links = Widgets.links(context, "next-trains", "dev.exact.app.ExactWidget_78", 7)
        val open = links.open()
        val deep1 = links.link("/trains/1", 0)
        val deep2 = links.link("/trains/2", 1)
        val refresh = links.link("exact-widget:refresh", 2)
        val configure = links.link("exact-widget:configure", 3)
        assertEquals(5, setOf(open, deep1, deep2, refresh, configure).size)
    }

    private fun registerTestProvider(className: String, kind: String): ComponentName {
        val comp = ComponentName(context.packageName, className)
        val pm = Shadows.shadowOf(context.packageManager)
        val receiverInfo = ActivityInfo().apply {
            packageName = context.packageName
            name = className
            metaData = Bundle().apply { putString("dev.exact.widget.kind", kind) }
        }
        pm.addOrUpdateReceiver(receiverInfo)
        val info = AppWidgetProviderInfo().apply { provider = comp }
        val awm = Shadows.shadowOf(AppWidgetManager.getInstance(context))
        awm.addInstalledProvidersForProfile(null, info)
        return comp
    }

    private fun allViews(view: View): List<View> = buildList {
        add(view)
        if (view is ViewGroup) for (i in 0 until view.childCount) addAll(allViews(view.getChildAt(i)))
    }

    @Test
    fun failed_or_over_budget_replacement_after_sign_out_publishes_unavailable_fallback() {
        val manager = AppWidgetManager.getInstance(context)
        val shadow = Shadows.shadowOf(manager)
        val id = shadow.createWidget(Provider::class.java, R.layout.exact_widget_root)
        val links = Widgets.links(context, "account", "dev.exact.widgets.Provider", id)

        // Initial render for Account A succeeds at initial empty store-generation.
        val accountNode = Node.parse(JSONObject("""{"x":0,"y":0,"w":120,"h":40,"lines":[
            {"text":"Account A $900","x":0,"top":0,"height":16,"baseline":12,"width":100,"runs":[
                {"start":0,"end":14,"x":0,"width":100,"size":14,"color":{"m":4,"a":100}}]}]}"""))
        val accountViews = Inflater(context, links, 0.0, 0L).widget(accountNode, Widgets.INSET)
        assertTrue(Widgets.deliverPlacement(context, manager, id, links, expectedStoreGeneration = "") { accountViews })
        assertTrue(
            "Account A text initially rendered",
            allViews(shadow.getViewFor(id)).filterIsInstance<TextView>().any { it.text.toString() == "Account A $900" },
        )

        // User signs out (store-generation "" -> "rev-1"); replacement exceeds the 500 KB budget -> buildViews returns null.
        File(storeDir, "store-generation").apply { parentFile?.mkdirs(); writeText("rev-1") }
        assertFalse(Widgets.deliverPlacement(context, manager, id, links, expectedStoreGeneration = "rev-1") { null })
        val afterOverBudget = allViews(shadow.getViewFor(id)).filterIsInstance<TextView>().map { it.text.toString() }
        assertFalse("Account A must not remain on screen after over-budget failure", "Account A $900" in afterOverBudget)
        assertTrue("account-free unavailable fallback published ($afterOverBudget)", afterOverBudget.any { it.startsWith("Open ") })

        // Re-render Account A, then fail with inflate exception -> unavailable fallback replaces it.
        assertTrue(Widgets.deliverPlacement(context, manager, id, links, expectedStoreGeneration = "rev-1") { accountViews })
        assertFalse(Widgets.deliverPlacement(context, manager, id, links, expectedStoreGeneration = "rev-1") { throw IllegalStateException("inflate failed") })
        val afterUnsupported = allViews(shadow.getViewFor(id)).filterIsInstance<TextView>().map { it.text.toString() }
        assertFalse("Account A must not remain on screen after inflate exception", "Account A $900" in afterUnsupported)

        // Concurrent sign-out during inflation (expected "rev-1", disk moved to "rev-2") -> unavailable fallback replaces it.
        assertTrue(Widgets.deliverPlacement(context, manager, id, links, expectedStoreGeneration = "rev-1") { accountViews })
        assertFalse(Widgets.deliverPlacement(context, manager, id, links, expectedStoreGeneration = "rev-1") {
            File(storeDir, "store-generation").writeText("rev-2")
            accountViews
        })
        val afterRace = allViews(shadow.getViewFor(id)).filterIsInstance<TextView>().map { it.text.toString() }
        assertFalse("Account A must not remain on screen after concurrent sign-out", "Account A $900" in afterRace)
    }

    @Test
    fun picker_preview_blocks_app_storage_redacts_keyguard_and_schedules_rate_limit_retry() {
        val kind = "preview-privacy"
        val className = "dev.exact.widgets.PreviewTestProvider"
        registerTestProvider(className, kind)

        // Place a real account avatar under app:/data/avatar.png.
        val appData = File(context.filesDir, "data/exact/dev.exact.demo/data").apply { mkdirs() }
        val avatarFile = File(appData, "avatar.png")
        val avatarBmp = Bitmap.createBitmap(16, 16, Bitmap.Config.ARGB_8888).apply { eraseColor(AndroidColor.RED) }
        avatarFile.outputStream().use { avatarBmp.compress(Bitmap.CompressFormat.PNG, 100, it) }
        avatarBmp.recycle()

        try {
            val root = Node.parse(JSONObject("""{"x":0,"y":0,"w":120,"h":80,
                "children":[
                    {"x":0,"y":0,"w":24,"h":24,"privacy":"public","image":{"src":"app:/data/avatar.png","fit":"cover"}},
                    {"x":0,"y":30,"w":120,"h":20,"privacy":"private","lines":[
                        {"text":"Secret Balance","x":0,"top":0,"height":16,"baseline":12,"width":100,"runs":[
                            {"start":0,"end":14,"x":0,"width":100,"size":14,"color":{"m":4,"a":100}}]}]}]}"""))

            // First call: keyguard succeeds, home gets rate-limited -> cooldown + retry alarm scheduled.
            val published = ArrayList<Pair<Int, RemoteViews>>()
            val nowMs = 1_000_000L
            val ok1 = Widgets.publishPreviewForRoot(
                context = context,
                kind = kind,
                provider = className,
                previewSize = SizeF(152f, 112f),
                root = root,
                stamp = "stamp-1",
                nowMs = nowMs,
            ) { category, views ->
                published += category to views
                category == AppWidgetProviderInfo.WIDGET_CATEGORY_KEYGUARD
            }
            assertFalse("rate-limited home publish returns false", ok1)
            assertEquals(
                listOf(AppWidgetProviderInfo.WIDGET_CATEGORY_KEYGUARD, AppWidgetProviderInfo.WIDGET_CATEGORY_HOME_SCREEN),
                published.map { it.first },
            )
            // Verify keyguard preview redacted private text AND neither category loaded app:/data/avatar.png.
            val kgApplied = published[0].second.apply(context, FrameLayout(context))
            val kgTexts = allViews(kgApplied).filterIsInstance<TextView>().map { it.text.toString() }
            assertFalse("keyguard preview must redact private text ($kgTexts)", "Secret Balance" in kgTexts)
            val homeApplied = published[1].second.apply(context, FrameLayout(context))
            val homeTexts = allViews(homeApplied).filterIsInstance<TextView>().map { it.text.toString() }
            assertTrue("home preview shows sample text", "Secret Balance" in homeTexts)
            // No ImageView inside content should have loaded the app:/ avatar bitmap (allowAppStorage = false).
            val homeImages = allViews(homeApplied.findViewById(R.id.exact_widget_content)).filterIsInstance<ImageView>()
            assertTrue("app:/ account avatar must not be decoded into picker preview", homeImages.isEmpty())

            // Cooldown + AlarmManager retry must be scheduled.
            assertEquals(nowMs + Widgets.PREVIEW_COOLDOWN_MS, Store.previewCooldownUntil(context, kind))
            assertTrue(Store.hasPendingPreviewRetry(context, kind))
            val alarmShadow = Shadows.shadowOf(context.getSystemService(AlarmManager::class.java))
            val retryAlarm = alarmShadow.scheduledAlarms.firstOrNull { alarm ->
                Shadows.shadowOf(alarm.operation).savedIntent.action == Provider.ACTION_REFRESH_PREVIEWS
            }
            assertNotNull("rate-limited preview must schedule ACTION_REFRESH_PREVIEWS retry alarm", retryAlarm)
            assertEquals(nowMs + Widgets.PREVIEW_COOLDOWN_MS, retryAlarm!!.triggerAtTime)

            // Retry after cooldown: only HOME_SCREEN needs publishing (keyguard already stamped), and cooldown clears.
            published.clear()
            val ok2 = Widgets.publishPreviewForRoot(
                context = context,
                kind = kind,
                provider = className,
                previewSize = SizeF(152f, 112f),
                root = root,
                stamp = "stamp-1",
                nowMs = nowMs + Widgets.PREVIEW_COOLDOWN_MS + 1L,
            ) { category, views ->
                published += category to views
                true
            }
            assertTrue(ok2)
            assertEquals(listOf(AppWidgetProviderInfo.WIDGET_CATEGORY_HOME_SCREEN), published.map { it.first })
            assertFalse(Store.hasPendingPreviewRetry(context, kind))
            assertEquals("stamp-1", Store.previewStamp(context, kind, Widgets.PREVIEW_HOME))
            assertEquals("stamp-1", Store.previewStamp(context, kind, Widgets.PREVIEW_KEYGUARD))
        } finally {
            appData.parentFile?.deleteRecursively()
        }
    }

    @Test
    fun combined_enable_and_update_broadcast_calls_go_async_once() {
        var goAsyncCalls = 0
        var onEnabledCalls = 0
        var onUpdateCalls = 0
        class CountingProvider : Provider() {
            override fun startAsync(): PendingResult? {
                goAsyncCalls++
                return null
            }
            override fun onEnabled(context: Context) { onEnabledCalls++ }
            override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) { onUpdateCalls++ }
        }
        val provider = CountingProvider()
        registerTestProvider(CountingProvider::class.java.name, "first-pin")
        val intent = Intent(Provider.ACTION_APPWIDGET_ENABLE_AND_UPDATE)
            .putExtra(AppWidgetManager.EXTRA_APPWIDGET_IDS, intArrayOf(17))
        provider.onReceive(context, intent)
        assertEquals("combined enable+update broadcast must take exactly one goAsync() lease", 1, goAsyncCalls)
        assertEquals(0, onEnabledCalls)
        assertEquals(0, onUpdateCalls)
    }

    @Test
    fun delivered_generation_rejects_in_tree_symlink_under_no_backup_files_dir() {
        val sha = "c".repeat(64)
        val updatesDir = File(context.noBackupFilesDir, "updates").apply { mkdirs() }
        val realGen = File(updatesDir, "real/entries/$sha/assets").apply { mkdirs() }
        val aliasGen = File(updatesDir, "alias")
        aliasGen.delete()
        Files.createSymbolicLink(aliasGen.toPath(), File(updatesDir, "real").toPath())
        try {
            val genFile = File(storeDir, "generation.json").apply { parentFile?.mkdirs() }
            genFile.writeText(JSONObject().put("dir", File(aliasGen, "entries/$sha/assets").absolutePath).put("apk", Store.cohort(context)).toString())
            assertNull("in-tree symlink under noBackupFilesDir must be rejected", Store.deliveredGeneration(context))

            genFile.writeText(JSONObject().put("dir", realGen.absolutePath).put("apk", Store.cohort(context)).toString())
            assertEquals(realGen.canonicalPath, Store.deliveredGeneration(context)?.dir?.canonicalPath)
        } finally {
            aliasGen.delete()
            updatesDir.deleteRecursively()
        }
    }

    @Test
    fun long_widget_kind_uses_bounded_slug_for_timelines_and_previews() {
        val longKind = "k".repeat(150)
        val slug = Store.kindSlug(longKind)
        assertTrue("bounded slug fits well under 255 bytes ($slug)", slug.length <= 40)
        val store = Store(context, longKind)
        val t = Timeline.admit("""[{"date":1000,"props":{"ok":true}}]""")
        store.keep("default", "embedded", "", t, 50_000.0)
        assertNotNull(store.timeline("default", "embedded", ""))
        Store.recordPreviewStamp(context, longKind, Widgets.PREVIEW_HOME, "s1")
        Store.recordPreviewCooldown(context, longKind, 9999L)
        assertEquals("s1", Store.previewStamp(context, longKind, Widgets.PREVIEW_HOME))
        assertEquals(9999L, Store.previewCooldownUntil(context, longKind))
    }

    @Test
    fun restore_and_forget_preserve_and_clear_per_placement_countdown_instants() {
        val provider = Provider()
        Store.saveInstant(context, 10, 60_000.0)
        Store.saveInstant(context, 11, 120_000.0)
        assertEquals(60_000.0, Store.instant(context, 10)!!, 0.0)
        provider.onRestored(context, intArrayOf(10, 11), intArrayOf(11, 12))
        assertNull(Store.instant(context, 10))
        assertEquals(60_000.0, Store.instant(context, 11)!!, 0.0)
        assertEquals(120_000.0, Store.instant(context, 12)!!, 0.0)
        provider.onDeleted(context, intArrayOf(11))
        assertNull(Store.instant(context, 11))
        assertEquals(120_000.0, Store.instant(context, 12)!!, 0.0)
    }

    @Test
    fun open_configure_activity_clears_previous_account_entities_on_sign_out_and_live_reload() {
        val prevLoader = Configure.entityLoader
        Configure.entityLoader = java.util.concurrent.Executor { it.run() }
        try {
            val comp = registerTestProvider(Provider::class.java.name, "books")
            val manager = AppWidgetManager.getInstance(context)
            val id = 77
            Shadows.shadowOf(manager).addBoundWidget(id, AppWidgetProviderInfo().apply { provider = comp })
            Row.testRows = listOf(
                Row.parse(JSONObject("""{"kind":"books","title":"Book","configuration":{"parameters":[
                    {"name":"book","type":"entity","title":"Book","entity":"book","entityTitle":"Book"}]}}""")),
            )
            val indexFile = File(context.filesDir, "exact-content-index.json")
            indexFile.writeText("""{"entries":[{"kind":"book","id":"a1","title":"Alice Secret Journal","description":"Private notes"}]}""")
            File(storeDir, "store-generation").apply { parentFile?.mkdirs(); writeText("1") }

            val intent = Intent(context, Configure::class.java).putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id)
            val controller = Robolectric.buildActivity(Configure::class.java, intent).create().start().resume()
            Shadows.shadowOf(android.os.Looper.getMainLooper()).idle()

            fun radioTexts(): List<String> = allViews(controller.get().window.decorView)
                .filterIsInstance<RadioButton>().map { it.text.toString() }
            assertTrue("Account A entity initially visible (${radioTexts()})", radioTexts().any { it.contains("Alice Secret Journal") })

            // Split-screen live sign-out while Configure remains visible: clear index + bump store-generation.
            indexFile.delete()
            File(storeDir, "store-generation").writeText("2")
            controller.get().scheduleEntityReload()
            Shadows.shadowOf(android.os.Looper.getMainLooper()).idle()
            assertFalse("Account A entity must disappear immediately on live sign-out", radioTexts().any { it.contains("Alice Secret Journal") })

            // App switch away and back after Bob signs in: onStart reloads Bob's entities.
            controller.pause().stop()
            indexFile.writeText("""{"entries":[{"kind":"book","id":"b1","title":"Bob Public Guide","description":"Shared"}]}""")
            File(storeDir, "store-generation").writeText("3")
            controller.start().resume()
            Shadows.shadowOf(android.os.Looper.getMainLooper()).idle()
            assertTrue("Bob entity appears on return (${radioTexts()})", radioTexts().any { it.contains("Bob Public Guide") })
            assertFalse("Alice entity never returns", radioTexts().any { it.contains("Alice Secret Journal") })

            // Process-death restoration across account switch discards Account A's saved search query.
            val savedState = Bundle()
            val searchEdit = allViews(controller.get().window.decorView).filterIsInstance<android.widget.EditText>().first()
            searchEdit.setText("Confidential")
            controller.saveInstanceState(savedState)
            controller.pause().stop().destroy()

            File(storeDir, "store-generation").writeText("rev-account-b")
            indexFile.writeText("""{"entries":[{"kind":"book","id":"b2","title":"Bob Guide","description":"Public"}]}""")
            val restored = Robolectric.buildActivity(Configure::class.java, intent).create(savedState).start().resume()
            Shadows.shadowOf(android.os.Looper.getMainLooper()).idle()
            val restoredSearch = allViews(restored.get().window.decorView).filterIsInstance<android.widget.EditText>().first()
            assertEquals("Account A search text must not restore after switching to B", "", restoredSearch.text.toString())
            restored.pause().stop().destroy()
            assertNotNull(comp)
        } finally {
            Configure.entityLoader = prevLoader
        }
    }

    @Test
    fun configure_entity_picker_filters_child_entries_by_parent_within() {
        val prevLoader = Configure.entityLoader
        Configure.entityLoader = java.util.concurrent.Executor { it.run() }
        try {
            val comp = registerTestProvider(Provider::class.java.name, "progress")
            val manager = AppWidgetManager.getInstance(context)
            val id = 88
            Shadows.shadowOf(manager).addBoundWidget(id, AppWidgetProviderInfo().apply { provider = comp })
            Row.testRows = listOf(
                Row.parse(JSONObject("""{"kind":"progress","title":"Reading Progress","configuration":{"parameters":[
                    {"name":"shelf","type":"entity","title":"Shelf","entity":"shelf","entityTitle":"Shelf"},
                    {"name":"book","type":"entity","title":"Book","entity":"book","entityTitle":"Book","within":"shelf"}
                ]}}""")),
            )
            File(context.filesDir, "exact-content-index.json").writeText(
                """{"entries":[
                    {"kind":"shelf","id":"s1","title":"Sci-Fi"},
                    {"kind":"shelf","id":"s2","title":"History"},
                    {"kind":"book","id":"b1","title":"Dune","within":["s1"]},
                    {"kind":"book","id":"b2","title":"SPQR","within":["s2"]}
                ]}""",
            )
            val intent = Intent(context, Configure::class.java).putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id)
            val controller = Robolectric.buildActivity(Configure::class.java, intent).create().start().resume()
            Shadows.shadowOf(android.os.Looper.getMainLooper()).idle()

            fun radioButtons() = allViews(controller.get().window.decorView).filterIsInstance<RadioButton>()
            // Before choosing a shelf, books from neither shelf are selectable.
            assertFalse(radioButtons().any { it.tag == "entity:book:b1" })
            assertFalse(radioButtons().any { it.tag == "entity:book:b2" })

            // Choosing Sci-Fi shelf offers ONLY Dune, not SPQR.
            radioButtons().first { it.tag == "entity:shelf:s1" }.performClick()
            assertTrue("Dune is offered under Sci-Fi", radioButtons().any { it.tag == "entity:book:b1" })
            assertFalse("SPQR must not be offered under Sci-Fi", radioButtons().any { it.tag == "entity:book:b2" })

            // Select Dune, then switch shelf to History -> Dune is cleared and only SPQR is offered.
            radioButtons().first { it.tag == "entity:book:b1" }.performClick()
            radioButtons().first { it.tag == "entity:shelf:s2" }.performClick()
            assertFalse("Dune disappears under History", radioButtons().any { it.tag == "entity:book:b1" })
            assertTrue("SPQR is offered under History", radioButtons().any { it.tag == "entity:book:b2" })

            controller.pause().stop().destroy()
            assertNotNull(comp)
        } finally {
            Configure.entityLoader = prevLoader
        }
    }

    @Test
    fun deliver_placement_catches_throwable_empty_timeline_persists_and_sensitive_triggers_keyguard_preview() {
        val manager = AppWidgetManager.getInstance(context)
        val links = object : Links {
            private fun intent(code: Int) = PendingIntent.getActivity(context, code, Intent(Intent.ACTION_MAIN), PendingIntent.FLAG_IMMUTABLE)
            override fun open() = intent(0)
            override fun link(href: String, index: Int) = intent(1 + index)
        }
        File(storeDir, "store-generation").apply { parentFile?.mkdirs(); writeText("rev-1") }
        val ok = Widgets.deliverPlacement(context, manager, 77, links, expectedStoreGeneration = "rev-1") {
            throw OutOfMemoryError("simulated bitmap OOM")
        }
        assertFalse("OutOfMemoryError must fall back cleanly to unavailable", ok)

        // Empty timeline backoff persists across resizes until a non-empty timeline is kept.
        val store = Store(context, "empty-kind")
        store.retry("default", "embedded", "", 900_000.0, emptyTimeline = true)
        assertTrue(store.isEmptyTimeline("default", "embedded", ""))
        store.keep("default", "embedded", "", Timeline.admit("""[{"date":1000,"props":{}}]"""), 900_000.0)
        assertFalse(store.isEmptyTimeline("default", "embedded", ""))

        // Inline privacy:"private" inside a public paragraph also triggers separate keyguard + home previews.
        val inlinePrivateRoot = Node.parse(JSONObject("""{"x":0,"y":0,"w":120,"h":60,"privacy":"public","background":{"m":3,"a":100},
            "children":[{"x":4,"y":4,"w":100,"h":20,"privacy":"public","lines":[
                {"text":"Balance: $900","x":0,"top":0,"height":16,"baseline":12,"width":100,"rtl":false,
                 "runs":[
                     {"start":0,"end":9,"x":0,"width":55,"size":14,"color":{"m":4,"a":100}},
                     {"start":9,"end":13,"x":55,"width":45,"size":14,"color":{"m":4,"a":100},"privacy":"private"}
                 ]}]}]}"""))
        val published = mutableListOf<Int>()
        val okPreview = Widgets.publishPreviewForRoot(
            context, "sens", "dev.exact.app.WidgetSens", SizeF(152f, 92f),
            inlinePrivateRoot, "stamp-sens", 1_000L,
        ) { category, _ ->
            published.add(category)
            true
        }
        assertTrue(okPreview)
        assertEquals(
            listOf(AppWidgetProviderInfo.WIDGET_CATEGORY_KEYGUARD, AppWidgetProviderInfo.WIDGET_CATEGORY_HOME_SCREEN),
            published,
        )
    }
}
