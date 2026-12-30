package exact.android

import android.app.Activity
import android.content.ContentResolver
import android.content.Intent
import android.view.DragEvent
import android.view.View
import java.io.File
import java.nio.ByteBuffer
import kotlin.concurrent.thread

internal const val FILE_DROPS = true

open class DropHost : SelectHost() {
    internal val dropFilters = HashMap<Int, DropFilter>()
    internal val droppedFiles = ArrayList<File>()
}

internal fun SceneState.releaseDroppedFiles() {
    if (droppedFiles.isEmpty()) return
    val folders = droppedFiles.toList()
    droppedFiles.clear()
    thread(name = "ExactFiles") { folders.forEach { it.deleteRecursively() } }
}

internal fun SceneState.clearDrops() = dropFilters.clear()

internal fun SceneState.readDrops(buf: ByteBuffer) {
    if (buf.remaining() < 4 || buf.getInt(buf.position()) != 0x504f5244) return // DROP
    buf.int
    check(buf.remaining() >= 4)
    val count = buf.int
    check(count in 0..buf.remaining() / 8)
    dropFilters.clear()
    repeat(count) {
        check(buf.remaining() >= 8)
        dropFilters[buf.int] = DropFilter(readUtf8(buf))
    }
}

internal class DropFilter(val value: String) {
    val accept = FileAccept(value.split(',').joinToString(",") {
        when (it.trim().lowercase()) {
            "files", "x-exact/file" -> "*/*"
            else -> it
        }
    })
}

internal class DropHit(val id: Int, val generation: Int, val filter: DropFilter, val x: Float, val y: Float) {
    fun same(other: DropHit) = id == other.id && generation == other.generation
}

internal class DropPath(val scene: SceneState) : HashSet<Int>() {
    val hits = ArrayList<DropHit>()
}

internal fun HashSet<Int>?.isDropPath() = this is DropPath

internal fun HashSet<Int>.includeDrop(node: SceneNode, x: Float, y: Float) {
    if (this !is DropPath || node.isDisabled || node.isPointerNone || node.unseen) return
    val filter = scene.dropFilters[node.id] ?: return
    hits.add(DropHit(node.id, node.generation, filter, x, y))
}

internal fun ExactCanvasView.installDrops() {
    val activity = context as? ExactActivity ?: return
    val drops = fileDrops(activity, { event -> activity.requestDragAndDropPermissions(event)?.let { it::release } }) { hit, kind, value, done ->
        val revision = scene.revision
        activity.owner.execute {
            val h = activity.sessionHandle
            val taken = h != 0L && Native.nativeEvent(h, revision, hit.id, hit.generation, kind, value, activity.nowMs())
            if (h != 0L) activity.drainOwner()
            activity.runOnUiThread { done(taken) }
        }
    }
    setOnDragListener { _, event -> drops.drag(event) }
    addOnAttachStateChangeListener(object : View.OnAttachStateChangeListener {
        override fun onViewAttachedToWindow(v: View) {}
        override fun onViewDetachedFromWindow(v: View) = drops.close()
    })
}

internal fun ExactCanvasView.fileDrops(
    activity: Activity,
    grant: (DragEvent) -> (() -> Unit)?,
    send: (DropHit, Int, String, (Boolean) -> Unit) -> Unit,
) = FileDrops(activity, scene, { scene.windowRootOf(renderRootOverride) }, { x, y ->
    val path = DropPath(scene)
    hitTestScene(scene, renderRootOverride, ::gestureTransform, x, y, over = path)
    path.hits
}, grant, ::pagePoint, send)

private const val DROP = 32
private const val ENTER = 33
private const val OVER = 34
private const val LEAVE = 35

internal class FileDrops(
    private val activity: Activity,
    private val scene: SceneState,
    private val root: () -> Int,
    private val hits: (Float, Float) -> List<DropHit>,
    private val grant: (DragEvent) -> (() -> Unit)?,
    private val pagePoint: (Float, Float) -> Pair<Float, Float>,
    private val send: (DropHit, Int, String, (Boolean) -> Unit) -> Unit,
) {
    private var types = emptyList<String>()
    private var offer = ""
    private var entered = emptyList<DropHit>()
    private var pending: DropHit? = null
    private var x = 0f
    private var y = 0f

    private fun wire(hit: DropHit) = "$offer\n$x\n$y\n${hit.x}\n${hit.y}\n"

    private fun leave(hit: DropHit) = send(hit, LEAVE, wire(hit)) {}

    private fun change(next: List<DropHit>, viewportX: Float = x, viewportY: Float = y) {
        for (hit in entered) if (next.none(hit::same)) leave(hit)
        x = viewportX
        y = viewportY
        for (hit in next.asReversed()) {
            if (entered.none(hit::same)) send(hit, ENTER, wire(hit)) {}
        }
        entered = next
    }

    fun drag(event: DragEvent): Boolean {
        if (pending != null) return false
        when (event.action) {
            DragEvent.ACTION_DRAG_STARTED -> {
                change(emptyList())
                val description = event.clipDescription ?: return false
                types = (0 until description.mimeTypeCount).map {
                    Intent.normalizeMimeType(description.getMimeType(it)).orEmpty().trim()
                }.filter { '/' in it && !it.contains(',') && it.none(Char::isISOControl) }.distinct()
                offer = types.joinToString(",", prefix = "Files,")
                return types.isNotEmpty() && scene.dropFilters.values.any { types.all(it.accept::mayTake) }
            }
            DragEvent.ACTION_DRAG_LOCATION, DragEvent.ACTION_DROP -> {
                val density = activity.resources.displayMetrics.density
                val x = event.x / density
                val y = event.y / density
                val (pageX, pageY) = pagePoint(x, y)
                change(hits(x, y).filter { types.all(it.filter.accept::mayTake) }, pageX, pageY)
                if (event.action == DragEvent.ACTION_DROP) {
                    val accepted = drop(event)
                    if (!accepted) change(emptyList())
                    return accepted
                }
                for (hit in entered) send(hit, OVER, wire(hit)) {}
            }
            DragEvent.ACTION_DRAG_EXITED, DragEvent.ACTION_DRAG_ENDED -> change(emptyList())
        }
        return true
    }

    private fun drop(event: DragEvent): Boolean {
        val hit = entered.firstOrNull() ?: return false
        val clip = event.clipData ?: return false
        val uris = (0 until clip.itemCount).map {
            clip.getItemAt(it).uri?.takeIf { uri -> uri.scheme == ContentResolver.SCHEME_CONTENT } ?: return false
        }
        if (uris.isEmpty()) return false
        val release = runCatching { grant(event) }.getOrNull()
        for (index in 1 until entered.size) leave(entered[index])
        entered = emptyList()
        pending = hit
        if (release == null) {
            finish(hit, null, false)
            return false
        }
        thread(name = "ExactFiles") {
            val result = runCatching {
                val resolver = activity.applicationContext.contentResolver
                resolver.copyFiles(uris, hit.filter.accept, File(activity.cacheDir, "tmp/picked"))
            }
            activity.runOnUiThread {
                runCatching { release() }
                finish(hit, result.getOrNull(), result.exceptionOrNull() is RefusedFile)
            }
        }
        return true
    }

    private fun finish(hit: DropHit, files: PickedFiles?, refused: Boolean) {
        if (pending !== hit) {
            files?.discard()
            return
        }
        val node = scene.nodes[hit.id]
        val live = !activity.isDestroyed && node?.generation == hit.generation &&
            !node.isDisabled && !scene.isHiddenByCoverOrInert(hit.id, root()) && scene.dropFilters[hit.id]?.value == hit.filter.value
        if (!live || files == null) pending = null
        if (!live) {
            files?.discard()
            if (node?.generation == hit.generation && !activity.isDestroyed) leave(hit)
            return
        }
        if (files == null) {
            leave(hit)
            if (!refused) send(hit, FILE_ERROR, "") {}
            return
        }
        send(hit, DROP, wire(hit) + files.value) { taken ->
            // The action can dismiss its own sheet before its answer reaches the canvas.
            val attached = pending === hit
            if (attached) pending = null
            if (taken && !activity.isDestroyed) {
                files.directory?.let(scene.droppedFiles::add)
            } else {
                files.discard()
                if (attached && !activity.isDestroyed) leave(hit)
            }
        }
    }

    fun close() {
        pending = null
        entered = emptyList()
    }
}
