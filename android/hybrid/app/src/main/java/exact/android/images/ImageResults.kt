package exact.android.images

import exact.android.KIND_IMAGE
import exact.android.SceneState
import java.util.concurrent.ConcurrentLinkedQueue
import java.util.concurrent.atomic.AtomicBoolean

// NativeEvent ordinals checked against the scene table by the hybrid session test.
internal const val IMAGE_LOAD = 21
internal const val IMAGE_ERROR = 38

/** A new object for each mount or source change, including A -> B -> A. */
internal class ImageRequest(
    val id: Int,
    val generation: Int,
    val sceneGeneration: Int,
    val url: String,
) {
    val completed = AtomicBoolean(false)

    fun current(scene: SceneState): Boolean {
        val node = scene.nodes[id] ?: return false
        return scene.generation == sceneGeneration && node.generation == generation &&
            node.kind == KIND_IMAGE && node.imageUrl == url
    }
}

/** Workers claim a single completion per request. The UI owns the displayed targets. */
internal class ImageResults(
    private val scene: SceneState,
    private val post: (Long, Int, Int, Int, (Boolean) -> Unit) -> Unit,
) {
    private val active = HashMap<Int, ImageRequest>()
    private val ready = ConcurrentLinkedQueue<Pair<ImageRequest, Int>>()
    private var posting = false

    fun sync() {
        active.values.removeAll { !it.current(scene) }
    }

    fun request(id: Int, url: String): ImageRequest? {
        val node = scene.nodes[id] ?: return null
        if (node.kind != KIND_IMAGE || node.imageUrl != url) return null
        val request = active.getOrPut(id) { ImageRequest(id, node.generation, scene.generation, url) }
        return request.takeUnless { it.completed.get() }
    }

    fun complete(request: ImageRequest, loaded: Boolean) {
        if (request.completed.compareAndSet(false, true)) {
            ready.add(request to if (loaded) IMAGE_LOAD else IMAGE_ERROR)
        }
    }

    fun flush() {
        if (posting) return
        while (true) {
            val (request, kind) = ready.peek() ?: return
            if (active[request.id] !== request || !request.current(scene)) {
                ready.remove()
                continue
            }
            // One handler can replace the next image. Wait for its publication and
            // retry the head only if another publication preceded us on the owner.
            posting = true
            post(scene.revision, request.id, request.generation, kind) { retry ->
                if (!retry) ready.remove()
                posting = false
                flush()
            }
            return
        }
    }
}
