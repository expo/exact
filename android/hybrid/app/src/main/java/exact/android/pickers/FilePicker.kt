package exact.android

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.ContentResolver
import android.content.Intent
import android.os.Build
import android.os.ext.SdkExtensions
import android.provider.MediaStore
import android.widget.Toast
import java.io.File
import java.io.IOException
import java.nio.ByteBuffer
import kotlin.concurrent.thread

internal const val FILE_INPUTS = true

/** Local calls take the request codes from 0x4000 on. */
internal const val PICK_FILES = 0x3ff0

/** In the flags of the scene's `FormControl` row. */
private const val MULTIPLE = 32
private const val FILE_FOLDERS = FOLDER != 0

/** In the `native_events` of `scene/tables/scene.json`. */
internal const val PICKED_INPUT = 19
internal const val PICKED_CHANGE = 20
internal const val FILE_CANCEL = 48

internal class FileInput(
    val generation: Int,
    val accept: String,
    val multiple: Boolean,
    var caption: String,
    val folder: Boolean = false,
)

open class FileInputHost : DropHost() {
    internal val fileInputs = HashMap<Int, FileInput>()
}

/** The text of the node arrives as its `accept`, and its button shows the caption instead. */
internal fun SceneState.readFileInput(node: SceneNode, buf: ByteBuffer) {
    val flags = buf.int
    val folder = flags and FOLDER != 0
    // A whole scene keeps the inputs, so that they keep the names of their files.
    val old = fileInputs[node.id]?.takeIf { it.generation == node.generation && it.folder == folder }
    fileInputs[node.id] = FileInput(
        node.generation, node.text, flags and MULTIPLE != 0,
        old?.caption ?: if (FILE_FOLDERS && folder) "Choose folder" else "Choose file", folder,
    )
    nameFileInput(node)
}

private fun SceneState.nameFileInput(node: SceneNode, old: String = "") {
    node.text = fileInputs.getValue(node.id).caption
    if (node.label.isNotEmpty()) node.label = "${node.label.removeSuffix(", $old")}, ${node.text}"
}

internal fun SceneState.isFileInput(id: Int) = id in fileInputs

internal fun SceneState.clearFileInputs() = fileInputs.clear()

internal fun SceneState.reconcileFileInputs() {
    fileInputs.entries.removeIf { (id, input) -> nodes[id]?.generation != input.generation }
}

/** `showPicker` also opens an input with `display: none`, which the scene marks as covered but not as inert. */
private fun SceneState.canChoose(id: Int, generation: Int): Boolean {
    val node = nodes[id] ?: return false
    return node.generation == generation && !node.isDisabled && !node.inert
}

/** The photo picker for an `accept` of all pictures or all videos (LLP 1069.002 D1), where the system has one. */
private fun FileAccept.photos(multiple: Boolean): Intent? {
    val type = types.singleOrNull()
    if (type != "image/*" && type != "video/*") return null
    val picker = Build.VERSION.SDK_INT >= 33 ||
        Build.VERSION.SDK_INT >= 30 && SdkExtensions.getExtensionVersion(Build.VERSION_CODES.R) >= 2
    if (!picker) return null
    val intent = Intent(MediaStore.ACTION_PICK_IMAGES).setType(type)
    if (multiple) intent.putExtra(MediaStore.EXTRA_PICK_IMAGES_MAX, MediaStore.getPickImagesMaxLimit())
    return intent
}

private fun FileAccept.intent(multiple: Boolean): Intent {
    val offered = if (null in types || "*/*" in types) emptyList() else types.filterNotNull().distinct()
    val intent = Intent(Intent.ACTION_OPEN_DOCUMENT)
        .addCategory(Intent.CATEGORY_OPENABLE)
        .setType(offered.singleOrNull() ?: "*/*")
        .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, multiple)
    if (offered.size > 1) intent.putExtra(Intent.EXTRA_MIME_TYPES, offered.toTypedArray())
    return intent
}

internal class FileRequest(
    val node: Int,
    val generation: Int,
    val accept: FileAccept,
    val multiple: Boolean,
    val folder: Boolean,
)

/**
 * Opens the system picker for one file input at a time, and delivers copies of the chosen files.
 * [send] says whether an action took one of the events.
 */
internal class FilePicker(
    private val activity: Activity,
    private val scene: SceneState,
    private val renamed: () -> Unit,
    private val send: (FileRequest, events: List<Int>, value: String, taken: (Boolean) -> Unit) -> Unit,
) {
    /** From the press until its files are copied. */
    private var request: FileRequest? = null
    private val delivered = ArrayList<PickedFiles>()

    /** Whether [id] is a file input, whose press this handled. */
    fun open(id: Int, generation: Int): Boolean {
        val input = scene.fileInputs[id] ?: return false
        if (request != null || !scene.canChoose(id, generation)) return true
        val next = FileRequest(id, generation, FileAccept(input.accept), input.multiple, input.folder)
        request = next
        val folder = FILE_FOLDERS && next.folder
        val photos = if (folder) null else next.accept.photos(next.multiple)
        if (photos != null) {
            try {
                activity.startActivityForResult(photos, PICK_FILES)
                return true
            } catch (_: ActivityNotFoundException) {
                // The system advertises the picker but has no activity for it.
            }
        }
        val files = if (folder) Intent(Intent.ACTION_OPEN_DOCUMENT_TREE) else next.accept.intent(next.multiple)
        try {
            activity.startActivityForResult(files, PICK_FILES)
        } catch (_: ActivityNotFoundException) {
            request = null
            fail(next)
        }
        return true
    }

    fun answer(resultCode: Int, data: Intent?) {
        val asked = request ?: return
        val clip = data?.clipData
        val files = when {
            resultCode != Activity.RESULT_OK -> emptyList()
            clip != null -> (0 until clip.itemCount).mapNotNull { clip.getItemAt(it).uri }
            else -> listOfNotNull(data?.data)
        }
        if (files.isEmpty()) {
            request = null
            return send(asked, listOf(FILE_CANCEL), "") {}
        }
        if (files.size > 1 && (asked.folder || !asked.multiple)) {
            request = null
            return fail(asked)
        }
        val resolver = activity.applicationContext.contentResolver
        val root = File(activity.cacheDir, "tmp/picked")
        thread(name = "ExactFiles") {
            val copied = runCatching {
                if (FILE_FOLDERS && asked.folder) {
                    val tree = files.single()
                    if (tree.scheme != ContentResolver.SCHEME_CONTENT) throw IOException("Missing provider")
                    val sources = resolver.folderFiles(tree, asked.accept)
                    if (sources.isEmpty()) PickedFiles(null, "0 files", "\u0000")
                    else resolver.copySources(sources, root)
                } else resolver.copyFiles(files, asked.accept, root)
            }
            activity.runOnUiThread { deliver(asked, copied) }
        }
    }

    /** The page is gone, and with it the place for an answer and the use of the copies. */
    fun close() {
        request = null
        delivered.forEach { it.discard() }
        delivered.clear()
    }

    private fun deliver(asked: FileRequest, copied: Result<PickedFiles>) {
        if (request !== asked) {
            copied.getOrNull()?.discard()
            return
        }
        request = null
        val files = copied.getOrElse { return fail(asked, FILE_FOLDERS && it.isFolderOverflow()) }
        send(asked, listOf(PICKED_INPUT, PICKED_CHANGE), files.value) { taken ->
            if (!taken || activity.isDestroyed) return@send files.discard()
            if (files.directory != null) delivered.add(files)
            rename(asked, files.caption)
        }
    }

    private fun rename(asked: FileRequest, caption: String) {
        val node = scene.nodes[asked.node] ?: return
        val input = scene.fileInputs[asked.node]?.takeIf { it.generation == asked.generation } ?: return
        val old = input.caption
        input.caption = caption
        scene.nameFileInput(node, old)
        scene.markEnclosingRowDirty(node.id)
        renamed()
    }

    private fun fail(asked: FileRequest, overflow: Boolean = false) {
        val reason = if (FILE_FOLDERS && overflow) "too-many-files" else ""
        send(asked, listOf(FILE_ERROR), reason) { taken ->
            if (!taken && scene.canChoose(asked.node, asked.generation)) {
                val message = if (FILE_FOLDERS && overflow) "Choose a folder with at most 10,000 matching files."
                    else "The file could not be opened."
                Toast.makeText(activity, message, Toast.LENGTH_LONG).show()
            }
        }
    }
}

open class FileInputActivity : LaunchQueueActivity() {
    internal var filePicker: FilePicker? = null

    /** An activity that Android made again has no request, and ignores the answer to an earlier one. */
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        if (requestCode != PICK_FILES) return super.onActivityResult(requestCode, resultCode, data)
        filePicker?.answer(resultCode, data)
    }

    override fun onDestroy() {
        filePicker?.close()
        super.onDestroy()
    }
}

internal fun ExactActivity.chooseFiles(id: Int, generation: Int): Boolean {
    val redraw = {
        canvasView.invalidate()
        dialogHost.invalidateCanvases()
    }
    val picker = filePicker ?: FilePicker(this, scene, redraw) { asked, events, value, taken ->
        val revision = scene.revision
        owner.execute {
            val h = sessionHandle
            var accepted = false
            if (h != 0L) {
                for (event in events) {
                    accepted = Native.nativeEvent(h, revision, asked.node, asked.generation, event, value, nowMs()) || accepted
                }
                drainOwner()
            }
            runOnUiThread { taken(accepted) }
        }
    }.also { filePicker = it }
    return picker.open(id, generation)
}
