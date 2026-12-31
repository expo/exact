package exact.android

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ContentProvider
import android.content.ContentValues
import android.content.Intent
import android.content.pm.ProviderInfo
import android.database.Cursor
import android.database.MatrixCursor
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Looper
import android.provider.DocumentsContract as Docs
import android.provider.MediaStore
import android.provider.OpenableColumns
import android.view.DragEvent
import java.io.File
import java.io.FileNotFoundException
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.TimeUnit.SECONDS
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowToast
import org.robolectric.util.ReflectionHelpers

private const val FILES = "exact.test.files"
private const val INPUT = 1
private const val GENERATION = 7

/** Each file has the last part of its URI as its key, and any name that the provider likes. */
class Files : ContentProvider() {
    val names = mutableMapOf<String, String?>("root" to "Album")
    val reads = mutableListOf<String>()

    val tree = Docs.buildTreeDocumentUri(FILES, "root")
    var listingExtras: Bundle? = Bundle()
    val children = mutableMapOf<String, List<String>>()

    fun photo(key: String, name: String) {
        register(Docs.buildDocumentUriUsingTree(tree, key), key, name, key)
    }

    fun add(key: String, name: String?, text: String = key): Uri =
        register(Uri.parse("content://$FILES/$key"), key, name, text)

    private fun register(uri: Uri, key: String, name: String?, text: String): Uri {
        names[key] = name
        // Avoid the file descriptor shadow that DocumentsTest replaces in this process.
        shadowOf(context!!.contentResolver).registerInputStreamSupplier(uri) {
            reads.add(key)
            if (key == "broken") throw FileNotFoundException(key)
            text.byteInputStream()
        }
        return uri
    }

    override fun onCreate() = true
    override fun query(uri: Uri, columns: Array<String>?, where: String?, values: Array<String>?, order: String?): Cursor {
        if (uri.lastPathSegment == "children") {
            return object : MatrixCursor(columns!!) {
                override fun getExtras() = listingExtras
            }.apply {
                for (key in children.getValue(Docs.getDocumentId(uri))) {
                    val mime = when {
                        key in children -> Docs.Document.MIME_TYPE_DIR
                        key == "null" -> null
                        key == "empty" -> ""
                        key == "note" -> "text/plain"
                        else -> "image/png"
                    }
                    newRow().add(Docs.Document.COLUMN_DOCUMENT_ID, key.ifEmpty { null })
                        .add(OpenableColumns.DISPLAY_NAME, names.getOrDefault(key, key))
                        .add(Docs.Document.COLUMN_MIME_TYPE, mime)
                }
            }
        }
        return MatrixCursor(arrayOf(OpenableColumns.DISPLAY_NAME)).apply { addRow(arrayOf(names[uri.lastPathSegment])) }
    }

    override fun getType(uri: Uri) = when {
        uri.lastPathSegment == "csv" -> "text/csv; charset=utf-8"
        uri.lastPathSegment == "broken" || uri.lastPathSegment!!.startsWith("png") -> "image/png"
        else -> null
    }
    override fun insert(uri: Uri, values: ContentValues?) = null
    override fun update(uri: Uri, values: ContentValues?, where: String?, args: Array<String>?) = 0
    override fun delete(uri: Uri, where: String?, args: Array<String>?) = 0
}

internal fun fileProvider() = Robolectric.buildContentProvider(Files::class.java)
    .create(ProviderInfo().apply { authority = FILES; grantUriPermissions = true }).get()

/** The copy and the removal of copies each run on a thread. */
internal fun awaitFileWork(before: Set<Thread> = emptySet()) = repeat(2) {
    for (thread in Thread.getAllStackTraces().keys - before) {
        if (thread.name != "ExactFiles") continue
        thread.join(SECONDS.toMillis(30))
        assertFalse("file worker is still running", thread.isAlive)
    }
    shadowOf(Looper.getMainLooper()).idle()
}

internal fun FileDrops.event(action: Int, clip: ClipData, x: Float = 10f): Boolean {
    val e = ReflectionHelpers.callStaticMethod<DragEvent>(DragEvent::class.java, "obtain")
    ReflectionHelpers.setField(e, "mAction", action)
    ReflectionHelpers.setField(e, "mX", x)
    ReflectionHelpers.setField(e, "mY", 20f)
    ReflectionHelpers.setField(e, "mClipDescription", clip.description)
    if (action == DragEvent.ACTION_DROP) ReflectionHelpers.setField(e, "mClipData", clip)
    return drag(e)
}

/** The system picker of a file input, from its intent to the copies that an app gets (LLP 1069.002 D4). */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [29, 36], manifest = Config.NONE)
class FilePickerTest {
    private val controller = Robolectric.buildActivity(Activity::class.java).setup()
    private val activity = controller.get()
    private val provider = fileProvider()
    private val scene = SceneState()
    private val copies = File(activity.cacheDir, "tmp/picked")
    private var takes = true
    private var redrawn = 0
    private val sent = mutableListOf<Pair<List<Int>, String>>()
    private val picker = FilePicker(activity, scene, { redrawn++ }) { asked, events, value, taken ->
        assertEquals(INPUT to GENERATION, asked.node to asked.generation)
        sent += events to value
        taken(takes && scene.nodes[INPUT]?.generation == asked.generation)
    }

    init {
        mount("")
    }

    @After fun close() {
        copies.deleteRecursively()
        controller.pause().stop().destroy()
    }

    /** What a scene with the input does to the state. */
    private fun mount(accept: String, multiple: Boolean = false, generation: Int = GENERATION, folder: Boolean = false) {
        val node = scene.nodes.getOrPut(INPUT) { SceneNode(INPUT) }.apply {
            kind = KIND_BUTTON
            flags = FLAG_PRESSABLE
            inert = false
            this.generation = generation
            text = accept
            label = "Import"
        }
        val flags = ByteBuffer.allocate(4).order(ByteOrder.LITTLE_ENDIAN)
        flags.putInt((if (folder) 512 else 0) or (if (multiple) 32 else 0))
        scene.readFileInput(node, flags.flip() as ByteBuffer)
        scene.reconcileFileInputs()
    }

    private fun open(accept: String, multiple: Boolean = false): Intent {
        mount(accept, multiple)
        assertTrue(picker.open(INPUT, GENERATION))
        return checkNotNull(shadowOf(activity).nextStartedActivityForResult).also {
            assertEquals(PICK_FILES, it.requestCode)
        }.intent
    }

    /** Answers the open picker, and waits for the copies. */
    private fun choose(vararg files: Uri) {
        val before = Thread.getAllStackTraces().keys
        val data = Intent()
        if (files.size == 1) data.data = files[0] else {
            data.clipData = ClipData("files", arrayOf("*/*"), ClipData.Item(files[0])).apply {
                for (file in files.drop(1)) addItem(ClipData.Item(file))
            }
        }
        picker.answer(Activity.RESULT_OK, data)
        awaitFileWork(before)
    }

    private fun left() = copies.walk().filter { it.isFile }.count()

    /** The path, name, type and size of each file in the last delivery. */
    private fun delivered(): List<List<String>> {
        assertEquals(listOf(PICKED_INPUT, PICKED_CHANGE), sent.last().first)
        return sent.last().second.split('\u0000').chunked(4)
    }

    private fun copy(path: String) = File(activity.cacheDir, path.removePrefix("app:/")).canonicalFile

    private fun album() {
        mount("image/*", folder = true)
        assertEquals("Choose folder", scene.nodes.getValue(INPUT).text)
        picker.open(INPUT, GENERATION)
        val intent = shadowOf(activity).nextStartedActivityForResult.intent
        assertEquals(Intent.ACTION_OPEN_DOCUMENT_TREE, intent.action)
        assertNull(intent.type)
    }

    @Test fun aFolderFiltersAtEveryDepthAndOrdersByUtf16Path() {
        provider.children["root"] = listOf("note", "last", "2026", "first")
        provider.children["2026"] = listOf("a", "note", "root")
        provider.photo("a", "a.png")
        provider.photo("last", "\uE000.png")
        provider.photo("first", "🌙.png")
        album()
        mount(".csv", folder = true)
        choose(provider.tree)
        val records = delivered()
        assertEquals(listOf(
            listOf("Album/2026/a.png", "image/png", "1"),
            listOf("Album/🌙.png", "image/png", "5"),
            listOf("Album/\uE000.png", "image/png", "4"),
        ), records.map { it.drop(1) })
        assertEquals(listOf("a", "first", "last"), records.map { copy(it.first()).readText() })
    }

    @Test fun closingTheChooserDiffersFromChoosingAFolderWithoutMatches() {
        provider.children["root"] = listOf("note")
        album()
        picker.answer(Activity.RESULT_CANCELED, null)
        album()
        choose(provider.tree)
        assertEquals(listOf(listOf(FILE_CANCEL) to "", listOf(PICKED_INPUT, PICKED_CHANGE) to "\u0000"), sent)
        assertTrue(copies.listFiles().isNullOrEmpty())
    }

    @Test fun aProviderCanOmitExtrasButCannotDeliverAPartialListing() {
        provider.children["root"] = listOf("a")
        provider.photo("a", "a.png")
        for (extra in listOf(
            Bundle().apply { putBoolean(Docs.EXTRA_LOADING, true) },
            Bundle().apply { putString(Docs.EXTRA_ERROR, "Offline") },
        )) {
            provider.listingExtras = extra
            album()
            choose(provider.tree)
            assertEquals(listOf(FILE_ERROR) to "", sent.single())
            sent.clear()
        }
        assertTrue(provider.reads.isEmpty())
        for (extra in listOf(null, Bundle().apply { putString(Docs.EXTRA_ERROR, null) },
            Bundle().apply { putString(Docs.EXTRA_ERROR, "") })) {
            provider.listingExtras = extra
            mount("image/*", folder = true)
            picker.open(INPUT, GENERATION)
            choose(provider.tree)
            assertEquals("Album/a.png", delivered().single()[1])
        }
        assertEquals("Import, a.png", scene.nodes.getValue(INPUT).label)
        mount("")
        assertEquals("Import, Choose file", scene.nodes.getValue(INPUT).label)
    }

    @Test fun anAlbumNeedsItsOwnName() {
        provider.children["root"] = listOf("a")
        provider.photo("a", "a.png")
        for (name in listOf(null, "", " ", ".", "..", "Album/")) {
            provider.names["root"] = name
            album()
            choose(provider.tree)
            assertEquals(name, listOf(FILE_ERROR) to "", sent.single())
            sent.clear()
        }
        assertTrue(provider.reads.isEmpty())
    }

    @Test fun anImageWithoutAProviderTypeUsesItsExtension() {
        shadowOf(android.webkit.MimeTypeMap.getSingleton()).addExtensionMimeTypeMapping("png", "image/png")
        provider.children["root"] = listOf("null", "empty", "note")
        provider.photo("null", "a.PNG")
        provider.photo("empty", "b.png")
        provider.photo("note", "c.png")
        album()
        choose(provider.tree)
        assertEquals(listOf("Album/a.PNG", "Album/b.png"), delivered().map { it[1] })
        assertTrue(delivered().all { it[2] == "image/png" })
    }

    @Test fun aFolderNameCannotAddAnEmptyOrParentPathComponent() {
        val keys = listOf("a", "b", "c", "d", "e")
        provider.children["root"] = keys
        for ((key, name) in keys.zip(listOf(".", "..", "", null, "folder/"))) {
            provider.names[key] = name
            provider.children[key] = listOf("$key.png")
            provider.photo("$key.png", "$key.png")
        }
        album()
        choose(provider.tree)
        assertEquals(keys.map { "Album/file/$it.png" }, delivered().map { it[1] })
    }

    @Test fun unfilteredFilesCanLackATypeOrUsableName() {
        provider.children["root"] = listOf("null")
        provider.photo("null", "unnamed/")
        mount("", folder = true)
        picker.open(INPUT, GENERATION)
        choose(provider.tree)
        assertEquals(listOf("Album/file", "application/octet-stream", "4"), delivered().single().drop(1))
    }

    @Test fun anEntryWithoutAnIdFailsTheWholeSelection() {
        provider.children["root"] = listOf("a", "")
        provider.photo("a", "a.png")
        album()
        choose(provider.tree)
        assertEquals(listOf(FILE_ERROR) to "", sent.single())
        assertTrue(provider.reads.isEmpty())
    }

    @Test fun multipleStillChoosesOneTree() {
        mount("", multiple = true, folder = true)
        picker.open(INPUT, GENERATION)
        choose(provider.tree, provider.tree)
        assertEquals(listOf(FILE_ERROR) to "", sent.single())
        assertTrue(provider.reads.isEmpty())
    }

    @Test fun theFolderLimitIsCheckedBeforeOpeningFiles() {
        provider.photo("1.png", "1.png")
        provider.children["root"] = (1..10001).map { "$it.png" }
        album()
        choose(provider.tree)
        assertEquals(listOf(FILE_ERROR) to "too-many-files", sent.single())
        assertNull(ShadowToast.getLatestToast())
        takes = false
        album()
        choose(provider.tree)
        assertEquals("Choose a folder with at most 10,000 matching files.", ShadowToast.getTextOfLatestToast())
        assertTrue(provider.reads.isEmpty())
        assertEquals(0, left())
    }

    @Test fun oneFailedReadDiscardsTheWholeAlbum() {
        provider.children["root"] = listOf("a", "broken")
        provider.photo("a", "a.png")
        provider.photo("broken", "b.png")
        album()
        choose(provider.tree)
        assertEquals(listOf("a", "broken"), provider.reads)
        assertEquals(listOf(FILE_ERROR) to "", sent.single())
        assertEquals(0, left())
    }

    private val calls = mutableListOf<Pair<Int, Int>>()
    private val values = mutableListOf<String>()
    private var release: () -> Unit = {}
    private var nested = false
    private var onDrop: ((Boolean) -> Unit) -> Unit = { it(takes) }
    private var root = 0
    private val receiver = FileDrops(activity, scene, { root }, { x, y ->
        val inner = DropHit(INPUT, GENERATION, scene.dropFilters.getValue(INPUT), x, y)
        if (nested) listOf(inner, DropHit(2, GENERATION, inner.filter, x, y)) else listOf(inner)
    }, { release }, { x, y -> x to y }) { hit, kind, value, done ->
        calls += hit.id to kind
        values += value
        if (kind == 32) onDrop(done) else done(true)
    }

    private fun hover(uri: Uri = provider.add("table", "data.csv")): ClipData {
        scene.dropFilters[INPUT] = DropFilter(".csv")
        val clip = ClipData("files", arrayOf("text/plain"), ClipData.Item(uri))
        assertTrue(receiver.event(DragEvent.ACTION_DRAG_STARTED, clip))
        assertTrue(receiver.event(DragEvent.ACTION_DRAG_LOCATION, clip))
        return clip
    }

    @Test fun invalidClipEndsPreviewAtRelease() {
        assertFalse(receiver.event(DragEvent.ACTION_DROP, hover(Uri.parse("file:///data.csv"))))
        assertEquals(listOf(33, 34, 35), calls.map { it.second })
    }

    @Test fun refusedDeliveryEndsOnlyTheRemainingPreview() {
        nested = true
        takes = false
        assertTrue(receiver.event(DragEvent.ACTION_DROP, hover()))
        awaitFileWork()
        assertEquals(0, left())
        assertEquals(listOf(2 to 33, 1 to 33, 1 to 34, 2 to 34, 2 to 35, 1 to 32, 1 to 35), calls)
    }

    @Test fun aDropThatDismissesItsOwnSheetKeepsTheCopy() {
        lateinit var answer: (Boolean) -> Unit
        onDrop = { answer = it }
        assertTrue(receiver.event(DragEvent.ACTION_DROP, hover()))
        awaitFileWork()
        assertEquals(1, left())
        receiver.close()
        answer(true)
        awaitFileWork()
        assertEquals(1, left())
        scene.releaseDroppedFiles()
        awaitFileWork()
        assertEquals(0, left())
    }

    @Test fun anExtensionPreviewWaitsForTheProviderName() {
        val clip = hover(provider.add("notes", "notes.txt"))
        assertTrue(receiver.event(DragEvent.ACTION_DROP, clip))
        awaitFileWork()
        assertEquals(listOf(33, 34, 35), calls.map { it.second })
        assertTrue(provider.reads.isEmpty())
    }

    @Test fun anAcceptedDropSurvivesDetachingItsCanvas() {
        assertTrue(receiver.event(DragEvent.ACTION_DROP, hover()))
        awaitFileWork()
        val path = values.last().split('\n', limit = 6).last().substringBefore('\u0000')
        receiver.close()
        awaitFileWork()
        assertEquals("table", copy(path).readText())
        scene.releaseDroppedFiles()
        awaitFileWork()
        assertEquals(0, left())
    }

    @Test fun onlyOverlappingOffersPreviewAnImageTarget() {
        val uri = provider.add("png", "a.png")
        fun start(type: String) = receiver.event(DragEvent.ACTION_DRAG_STARTED,
            ClipData("files", arrayOf(type), ClipData.Item(uri)))
        scene.dropFilters[INPUT] = DropFilter("image/png")
        assertTrue(start("image/*"))
        assertTrue(start("*/*"))
        assertTrue(start(" IMAGE/PNG; charset=utf-8"))
        scene.dropFilters[INPUT] = DropFilter("image/*")
        assertFalse(start("text/plain"))
        assertFalse(start("audio/*"))
        assertFalse(start("text/*"))
    }

    @Test fun anInvisibleControlCannotHideADropTargetFromThePointer() {
        scene.roots = intArrayOf(INPUT, 2)
        scene.dropFilters[INPUT] = DropFilter("files")
        scene.nodes[2] = SceneNode(2).apply { flags = FLAG_PRESSABLE }
        for (id in scene.roots) scene.nodes.getValue(id).apply {
            width = 100f
            height = 100f
        }
        fun hit(): List<Int> {
            val path = DropPath(scene)
            hitTestScene(scene, 0, { null }, 10f, 20f, over = path)
            return path.hits.map { it.id }
        }
        assertTrue(hit().isEmpty())
        scene.nodes.getValue(2).opacity = 0f
        val over = hashSetOf<Int>()
        hitTestScene(scene, 0, { null }, 10f, 20f, over = over)
        assertEquals(setOf(2), over)
        assertEquals(listOf(INPUT), hit())
    }

    @Test fun malformedDropTablesAreRefused() {
        val results = listOf(intArrayOf(), intArrayOf(-1), intArrayOf(1), intArrayOf(1, INPUT),
            intArrayOf(2, INPUT, 4, 0, 2)).map { words ->
            val buffer = ByteBuffer.allocate(4 + 4 * words.size).order(ByteOrder.LITTLE_ENDIAN)
            buffer.putInt(0x504f5244)
            words.forEach { buffer.putInt(it) }
            runCatching { scene.readDrops(buffer.flip() as ByteBuffer) }.exceptionOrNull()?.javaClass
        }
        assertEquals(List(results.size) { IllegalStateException::class.java }, results)
    }

    @Test fun aResetForgetsDropTargets() {
        hover()
        scene.resetOnDecodeFailure()
        assertTrue(scene.dropFilters.isEmpty())
    }

    @Test fun aSheetCanTakeFilesAboveACoveredRoute() {
        root = INPUT
        scene.nodes[2] = SceneNode(2).apply { flags = FLAG_COVERED }
        scene.nodes.getValue(INPUT).apply {
            parentId = 2
            flags = FLAG_DIALOG_ROOT
        }
        assertTrue(receiver.event(DragEvent.ACTION_DROP, hover()))
        awaitFileWork()
        assertEquals(listOf(33, 34, 32), calls.map { it.second })
        assertEquals(1, left())
    }

    @Test fun aChangedFilterDiscardsTheCopy() {
        assertTrue(receiver.event(DragEvent.ACTION_DROP, hover()))
        scene.dropFilters[INPUT] = DropFilter("image/*")
        awaitFileWork()
        assertEquals(listOf(33, 34, 35), calls.map { it.second })
        assertEquals(0, left())
    }

    @Test fun detachDiscardsTheCopyEvenIfReleaseThrows() {
        release = { throw SecurityException() }
        val clip = hover()
        assertTrue(receiver.event(DragEvent.ACTION_DROP, clip))
        assertFalse(receiver.event(DragEvent.ACTION_DRAG_STARTED, clip))
        receiver.close()
        awaitFileWork()
        assertEquals(0, left())
        assertEquals(listOf(33, 34), calls.map { it.second })
    }

    @Test fun leavingAnAncestorUsesItsLastPairOfCoordinates() {
        nested = true
        val clip = hover()
        nested = false
        receiver.event(DragEvent.ACTION_DRAG_LOCATION, clip, 40f)
        assertEquals(2 to 35, calls[4])
        assertEquals(values.first(), values[4])
    }

    @Test fun aDropHoldsOneGrantThroughBothCopiesAndRefusesMixedSelections() {
        val a = provider.add("png1", "one.png")
        val b = provider.add("png2", "two.png")
        val csv = provider.add("csv", "data.csv")
        val broken = provider.add("broken", "bad.png")
        val buffer = ByteBuffer.allocate(23).order(ByteOrder.LITTLE_ENDIAN)
        buffer.putInt(0x504f5244).putInt(1).putInt(INPUT).putInt(7).put("image/*".toByteArray())
        scene.readDrops(buffer.flip() as ByteBuffer)
        scene.roots = intArrayOf(INPUT)
        scene.nodes.getValue(INPUT).apply {
            width = 100f
            height = 100f
            flags = 0
        }
        var denied = true
        var grants = 0
        var releases = 0
        val drops = FileDrops(activity, scene, { 0 }, { x, y ->
            val path = DropPath(scene)
            hitTestScene(scene, 0, { null }, x, y, over = path)
            path.hits
        }, {
            if (denied) null else {
                grants++
                val release = { releases += 1 }
                release
            }
        }, { x, y -> x to y }) { _, kind, value, done ->
            sent += listOf(kind) to value
            done(true)
        }
        fun drag(second: Uri) {
            sent.clear()
            val clip = ClipData("files", arrayOf("image/png"), ClipData.Item(a)).apply {
                addItem(ClipData.Item(second))
            }
            val before = Thread.getAllStackTraces().keys
            for (action in listOf(DragEvent.ACTION_DRAG_STARTED, DragEvent.ACTION_DRAG_LOCATION,
                    DragEvent.ACTION_DROP, DragEvent.ACTION_DRAG_ENDED)) {
                drops.event(action, clip)
                if (action == DragEvent.ACTION_DROP && !denied) assertEquals(grants - 1, releases)
            }
            awaitFileWork(before)
            assertEquals(grants, releases)
        }
        drag(b)
        assertEquals(listOf(33, 34, 35, FILE_ERROR), sent.flatMap { it.first })
        assertEquals(0, left())
        denied = false
        drag(csv)
        assertTrue(provider.reads.isEmpty())
        assertEquals(listOf(33, 34, 35), sent.flatMap { it.first })
        assertEquals(0, left())
        drag(broken)
        assertEquals(listOf(33, 34, 35, FILE_ERROR), sent.flatMap { it.first })
        assertEquals(0, left())
        drag(b)
        assertEquals(3, releases)
        assertEquals(listOf(33, 34, 32), sent.flatMap { it.first })
        assertTrue(sent.first().second.startsWith("Files,image/png\n"))
        val records = sent.last().second.split('\n', limit = 6).last().split('\u0000').chunked(4)
        assertEquals(listOf("one.png", "two.png"), records.map { it[1] })
        assertEquals(listOf("png1", "png2"), records.map { copy(it[0]).readText() })
        drops.close()
        scene.releaseDroppedFiles()
        awaitFileWork()
        assertEquals(0, left())
    }

    @Test fun theIntentOffersWhatTheInputTakes() {
        shadowOf(android.webkit.MimeTypeMap.getSingleton()).addExtensionMimeTypeMapping("epub", "application/epub+zip")
        val several = open(".epub,image/*", multiple = true)
        assertEquals(Intent.ACTION_OPEN_DOCUMENT, several.action)
        assertEquals(setOf(Intent.CATEGORY_OPENABLE), several.categories)
        assertEquals("*/*", several.type)
        assertArrayEquals(arrayOf("application/epub+zip", "image/*"), several.getStringArrayExtra(Intent.EXTRA_MIME_TYPES))
        assertTrue(several.getBooleanExtra(Intent.EXTRA_ALLOW_MULTIPLE, false))
        picker.close()
        for ((accept, type) in listOf(" .EPUB " to "application/epub+zip", "" to "*/*", "*/*,image/*" to "*/*", "image/*,.unheard" to "*/*")) {
            val one = open(accept)
            assertEquals(type, one.type)
            assertNull(accept, one.getStringArrayExtra(Intent.EXTRA_MIME_TYPES))
            assertFalse(one.getBooleanExtra(Intent.EXTRA_ALLOW_MULTIPLE, true))
            picker.close()
        }
    }

    @Test fun photosAloneOpenThePhotoPickerWhereThereIsOne() {
        val modern = Build.VERSION.SDK_INT >= 33
        for ((accept, type) in listOf("image/*" to "image/*", " VIDEO/* " to "video/*")) {
            val one = open(accept)
            assertEquals(if (modern) MediaStore.ACTION_PICK_IMAGES else Intent.ACTION_OPEN_DOCUMENT, one.action)
            assertEquals(type, one.type)
            assertFalse(one.hasExtra(MediaStore.EXTRA_PICK_IMAGES_MAX))
            picker.close()
        }
        open("image/*")
        choose(provider.add("png", "a.png"))
        assertEquals("a.png", delivered().single()[1])
        val several = open("image/*", multiple = true)
        if (modern) assertTrue(several.getIntExtra(MediaStore.EXTRA_PICK_IMAGES_MAX, 0) > 1)
        else assertTrue(several.getBooleanExtra(Intent.EXTRA_ALLOW_MULTIPLE, false))
        picker.close()
        for (accept in listOf("image/*,video/*", "image/png", "image/*,.csv")) {
            assertEquals(accept, Intent.ACTION_OPEN_DOCUMENT, open(accept).action)
            picker.close()
        }
    }

    @Test fun aPhoneWithoutAPhotoPickerOpensItsFiles() {
        val asked = mutableListOf<String?>()
        val bare = object : Activity() {
            override fun startActivityForResult(intent: Intent, code: Int) {
                asked += intent.action
                if (intent.action == MediaStore.ACTION_PICK_IMAGES) throw ActivityNotFoundException()
            }
        }
        mount("image/*")
        FilePicker(bare, scene, {}) { _, _, _, _ -> error("no failure") }.open(INPUT, GENERATION)
        val expected = if (Build.VERSION.SDK_INT >= 33) {
            listOf(MediaStore.ACTION_PICK_IMAGES, Intent.ACTION_OPEN_DOCUMENT)
        } else listOf(Intent.ACTION_OPEN_DOCUMENT)
        assertEquals(expected, asked)
    }

    @Test fun mimeParametersDoNotChangeTheFileType() {
        val csv = provider.add("csv", "report.csv")
        for (filter in listOf("text/*", "text/csv")) {
            open(filter)
            choose(csv)
            assertEquals(filter, "report.csv", delivered().single()[1])
        }
    }

    @Test fun theFilterAtOpenAppliesToEveryAnswerInOrder() {
        shadowOf(android.webkit.MimeTypeMap.getSingleton()).addExtensionMimeTypeMapping("epub", "application/epub+zip")
        val book = provider.add("book", "Read.EPUB", "123")
        val picture = provider.add("png", "photo.png", "12345")
        val other = provider.add("other", "other.txt")
        open(".epub,image/*", multiple = true)
        choose(book, other, picture)
        assertEquals(listOf(FILE_ERROR) to "", sent.single())
        assertEquals(0, left())

        open(".epub,image/*", multiple = true)
        mount("text/plain")
        choose(picture, book)
        assertEquals(listOf(listOf("photo.png", "image/png", "5"),
            listOf("Read.EPUB", "application/octet-stream", "3")), delivered().map { it.drop(1) })
    }

    @Test fun filesOfOneNameKeepTheirOwnCopies() {
        open("", multiple = true)
        choose(provider.add("png1", "note.txt", "one"), provider.add("b", "note.txt", "three"))
        val (one, two) = delivered()
        assertEquals(listOf("note.txt", "image/png", "3"), one.drop(1))
        assertEquals(listOf("note.txt", "application/octet-stream", "5"), two.drop(1))
        assertEquals(listOf("one", "three"), listOf(one, two).map { copy(it[0]).readText() })
        assertEquals("2 files", scene.nodes.getValue(INPUT).text)
        assertEquals("Import, 2 files", scene.nodes.getValue(INPUT).label)
        assertEquals(1, redrawn)
        // Another scene with this input keeps its words, and a replacement does not.
        mount(".zip")
        assertEquals("Import, 2 files", scene.nodes.getValue(INPUT).label)
        mount("", generation = 8)
        assertEquals("Import, Choose file", scene.nodes.getValue(INPUT).label)
    }

    @Test fun aProviderCannotNameAPlaceOutsideTheFolder() {
        val names = listOf("../../../files/data/keys", "..", "", null, "a\u0000b\n.txt", "50% \\ off.txt", "é".repeat(300) + ".png")
        open("", multiple = true)
        choose(*names.mapIndexed { i, name -> provider.add("f$i", name) }.toTypedArray())
        val files = delivered()
        assertEquals(listOf("keys", "file", "file", "file", "ab.txt", "50% \\ off.txt", names.last()), files.map { it[1] })
        val folder = copy(files[0][0]).parentFile!!
        assertEquals(copies.canonicalFile, folder.parentFile)
        for (file in files) {
            assertEquals(folder, copy(file[0]).parentFile)
            assertTrue(copy(file[0]).isFile)
            assertNotNull(file[0], exact.android.images.AppFiles.forApp(activity.filesDir, activity.cacheDir).path(file[0]))
        }
        assertEquals("app:/tmp/picked/${folder.name}/0-keys", files[0][0])
    }

    @Test fun aCancelAndAFailureEachSendTheirOwnEvent() {
        open("")
        picker.answer(Activity.RESULT_CANCELED, null)
        open(".unheard")
        choose(provider.add("a", "Notes.UNHEARD"))
        assertEquals(listOf(listOf(FILE_CANCEL), listOf(PICKED_INPUT, PICKED_CHANGE)), sent.map { it.first })
        assertEquals("Notes.UNHEARD", scene.nodes.getValue(INPUT).text)

        // The whole choice fails with one of its files, and the button keeps its words.
        val good = provider.add("good", "good.unheard")
        val own = File(activity.cacheDir, "own.unheard").apply { writeText("a") }
        val refused = listOf(provider.add("text", "plain.txt"), provider.add("broken", "a.unheard"), Uri.fromFile(own))
        for (bad in refused) {
            open(".unheard", multiple = true)
            choose(good, bad)
            assertEquals("$bad", listOf(FILE_ERROR) to "", sent.last())
        }
        assertEquals("Notes.UNHEARD", scene.nodes.getValue(INPUT).text)
        assertEquals(1, left())
        assertNull(ShadowToast.getLatestToast())
        takes = false
        open(".unheard")
        choose(refused[0])
        assertEquals("The file could not be opened.", ShadowToast.getTextOfLatestToast())
    }

    @Test fun copiesLastUntilTheWindowClosesOrTheNextProcess() {
        val old = File(copies, "old").apply { mkdirs() }
        val file = provider.add("a", "a.txt")
        repeat(2) {
            open("")
            choose(file)
        }
        assertFalse(old.exists())
        assertEquals(2, left())
        picker.close()
        awaitFileWork()
        assertNull(copies.listFiles()?.firstOrNull())
    }

    @Test fun aLateAnswerLeavesNoFile() {
        val file = provider.add("a", "a.txt")
        for (leave in listOf<() -> Unit>({ scene.nodes.remove(INPUT); scene.reconcileFileInputs() }, { mount("", generation = 8) }, picker::close)) {
            open("")
            leave()
            choose(file)
            assertEquals(0, left())
            assertNull(copies.listFiles()?.firstOrNull())
        }
        // The page can also close while its files are copied.
        open("")
        val before = Thread.getAllStackTraces().keys
        picker.answer(Activity.RESULT_OK, Intent().setData(file))
        picker.close()
        awaitFileWork(before)
        assertNull(copies.listFiles()?.firstOrNull())
        // Android made the activity again, so nothing asked for this answer.
        val sentBefore = sent.size
        FilePicker(activity, scene, {}) { _, _, _, _ -> error("no request") }.answer(Activity.RESULT_OK, Intent().setData(file))
        assertEquals(sentBefore, sent.size)
    }

    @Test fun aPageThatEndsWhileAnActionRunsLeavesNoFile() {
        lateinit var answered: (Boolean) -> Unit
        val page = Robolectric.buildActivity(Activity::class.java).setup()
        val slow = FilePicker(page.get(), scene, {}) { _, _, _, taken -> answered = taken }
        slow.open(INPUT, GENERATION)
        val before = Thread.getAllStackTraces().keys
        slow.answer(Activity.RESULT_OK, Intent().setData(provider.add("a", "a.txt")))
        awaitFileWork(before)
        assertEquals(1, left())
        page.pause().stop().destroy()
        slow.close()
        answered(true)
        awaitFileWork(before)
        assertEquals(0, left())
    }

    @Test fun onePickerOpensForAnInputThatCanTakeFiles() {
        assertFalse(picker.open(2, GENERATION))
        for (block in listOf<(SceneNode) -> Unit>({ it.flags = FLAG_DISABLED }, { it.inert = true }, { it.generation++ })) {
            mount("")
            block(scene.nodes.getValue(INPUT))
            assertTrue(picker.open(INPUT, GENERATION))
            assertNull(shadowOf(activity).nextStartedActivityForResult)
        }
        // Covered, as the scene marks an input with `display: none`.
        mount("")
        scene.nodes.getValue(INPUT).flags = FLAG_COVERED
        assertTrue(picker.open(INPUT, GENERATION))
        assertNotNull(shadowOf(activity).nextStartedActivityForResult)
        assertTrue(picker.open(INPUT, GENERATION))
        assertNull(shadowOf(activity).nextStartedActivityForResult)
    }

    @Test fun aPhoneWithoutAPickerReportsAFailure() {
        var attempts = 0
        val bare = object : Activity() {
            override fun startActivityForResult(intent: Intent, code: Int) {
                attempts++
                throw ActivityNotFoundException()
            }
        }
        val events = mutableListOf<List<Int>>()
        val none = FilePicker(bare, scene, {}) { _, sent, _, taken -> events += sent; taken(true) }
        repeat(2) { assertTrue(none.open(INPUT, GENERATION)) }
        assertEquals(2, attempts)
        assertEquals(listOf(listOf(FILE_ERROR), listOf(FILE_ERROR)), events)
    }
}
