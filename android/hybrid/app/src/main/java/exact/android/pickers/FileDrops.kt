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
    internal val dropFilters = HashMap<Int, String>()
}

internal fun SceneState.readDrops(buf: ByteBuffer) {
    if (buf.remaining() < 4 || buf.getInt(buf.position()) != 0x504f5244) return // DROP
    buf.int
    dropFilters.clear()
    repeat(buf.int) { dropFilters[buf.int] = readUtf8(buf) }
}

internal data class DropHit(val id: Int, val generation: Int, val filter: String, val x: Float, val y: Float) {
    val accept = FileAccept(filter.split(',').joinToString(",") {
        when (it.trim().lowercase()) {
            "files", "x-exact/file" -> "*/*"
            else -> it
        }
    })
}

private class DropPath(val scene: SceneState) : HashSet<Int>() {
    val hits = ArrayList<DropHit>()
}

internal fun HashSet<Int>.includeDrop(node: SceneNode, x: Float, y: Float) {
    if (this !is DropPath || node.isDisabled || node.isPointerNone || node.unseen) return
    val filter = scene.dropFilters[node.id] ?: return
    hits.add(DropHit(node.id, node.generation, filter, x, y))
}

internal fun ExactCanvasView.installDrops() {
    val activity = context as? ExactActivity ?: return
    val drops = FileDrops(activity, scene, { x, y ->
        val path = DropPath(scene)
        hitTestScene(scene, renderRootOverride, ::gestureTransform, x, y, over = path)
        path.hits
    }, { event -> activity.requestDragAndDropPermissions(event)?.let { it::release } }) { hit, kind, value, done ->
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

private const val DROP = 32
private const val ENTER = 33
private const val OVER = 34
private const val LEAVE = 35

internal class FileDrops(
    private val activity: Activity,
    private val scene: SceneState,
    private val hits: (Float, Float) -> List<DropHit>,
    private val grant: (DragEvent) -> (() -> Unit)?,
    private val send: (DropHit, Int, String, (Boolean) -> Unit) -> Unit,
) {
    private var types = emptyList<String>()
    private var entered = emptyList<DropHit>()
    private var pending: DropHit? = null
    private val delivered = ArrayList<PickedFiles>()
    private var x = 0f
    private var y = 0f

    private fun wire(hit: DropHit) = "Files${types.joinToString("") { ",$it" }}\n$x\n$y\n${hit.x}\n${hit.y}\n"

    private fun leave(hit: DropHit) = send(hit, LEAVE, wire(hit)) {}

    private fun change(next: List<DropHit>) {
        entered.filter { old -> next.none { it.id == old.id && it.generation == old.generation } }.forEach(::leave)
        for (hit in next.asReversed()) {
            if (entered.none { it.id == hit.id && it.generation == hit.generation }) send(hit, ENTER, wire(hit)) {}
        }
        entered = next
    }

    fun drag(event: DragEvent): Boolean {
        when (event.action) {
            DragEvent.ACTION_DRAG_STARTED -> {
                change(emptyList())
                if (pending != null) return false
                val description = event.clipDescription ?: return false
                types = (0 until description.mimeTypeCount).map {
                    Intent.normalizeMimeType(description.getMimeType(it)).orEmpty()
                }.filter { '/' in it && !it.contains(',') && it.none(Char::isISOControl) }.distinct()
                return scene.dropFilters.isNotEmpty() && types.isNotEmpty()
            }
            DragEvent.ACTION_DRAG_LOCATION, DragEvent.ACTION_DROP -> {
                val density = activity.resources.displayMetrics.density
                x = event.x / density
                y = event.y / density
                change(hits(x, y).filter { types.all(it.accept::mayTake) })
                if (event.action == DragEvent.ACTION_DROP) return drop(event)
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
        entered.drop(1).forEach(::leave)
        entered = emptyList()
        pending = hit
        if (release == null) {
            finish(hit, null, false)
            return false
        }
        val resolver = activity.applicationContext.contentResolver
        val root = File(activity.cacheDir, "tmp/picked")
        thread(name = "ExactFiles") {
            val result = runCatching { resolver.copyFiles(uris, hit.accept, root) }
            activity.runOnUiThread {
                release()
                finish(hit, result.getOrNull(), result.exceptionOrNull() is RefusedFile)
            }
        }
        return true
    }

    private fun finish(hit: DropHit, files: PickedFiles?, refused: Boolean) {
        val node = scene.nodes[hit.id]
        val live = pending === hit && !activity.isDestroyed && node?.generation == hit.generation &&
            !node.isDisabled && !node.inert && scene.dropFilters[hit.id] == hit.filter
        if (pending === hit) pending = null
        if (!live) {
            files?.discard()
            return
        }
        if (files == null) {
            leave(hit)
            if (!refused) send(hit, FILE_ERROR, "") {}
            return
        }
        send(hit, DROP, wire(hit) + files.value) { taken ->
            if (taken && !activity.isDestroyed) delivered.add(files) else files.discard()
        }
    }

    fun close() {
        pending = null
        entered = emptyList()
        delivered.forEach { it.discard() }
        delivered.clear()
    }
}
