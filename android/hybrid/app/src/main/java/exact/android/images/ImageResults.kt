package exact.android.images

import exact.android.KIND_IMAGE
import exact.android.SceneNode
import exact.android.SceneState
import java.util.concurrent.ConcurrentLinkedQueue
import java.util.concurrent.atomic.AtomicInteger

// NativeEvent ordinals checked against the scene table by the hybrid session test.
internal const val IMAGE_LOAD = 21
internal const val IMAGE_ERROR = 38

/** A source reports once per mount, even when its handler changes the requested size. */
internal class ImageMount(node: SceneNode, private val sceneGeneration: Int) {
    val id = node.id
    val generation = node.generation
    private val url = node.imageUrl
    private var token = node.inputIdentity()
    @Volatile var request: ImageRequest? = null
    var delivered = false
    @Volatile var demanded = false

    fun blocked(scene: SceneState): Boolean {
        val node = scene.nodes[id] ?: return true
        return !demanded || node.isDisabled || node.inert
    }

    fun current(scene: SceneState, recovering: Boolean = false): Boolean {
        val node = scene.nodes[id] ?: return false
        if (scene.generation != sceneGeneration || node.generation != generation ||
            node.kind != KIND_IMAGE || node.imageUrl != url
        ) return false
        // A torn delta cleared the entire node pool, including surviving input tokens.
        if (recovering) token = node.inputIdentity()
        return node.inputToken === token
    }

    fun target(key: ImageCacheKey?, cachedFailure: Boolean = false): ImageRequest? {
        val old = request
        if (old != null && old.key == key) {
            val kind = old.kind.get()
            if (kind == 0) return old
            if (kind == IMAGE_LOAD || cachedFailure) return null
        }
        // A retry or a cached success supersedes a queued failure, even at the same size.
        return ImageRequest(this, key).also { request = it }
    }
}

internal class ImageRequest(val mount: ImageMount, val key: ImageCacheKey?) {
    val kind = AtomicInteger()
    var deferred = false
    fun current() = mount.request === this
}

/** Workers claim a single completion per request. The UI owns the displayed targets. */
internal class ImageResults(
    private val scene: SceneState,
    private val post: (Long, ImageRequest, (Boolean) -> Unit) -> Unit,
) {
    private val active = HashMap<Int, ImageMount>()
    private val ready = ConcurrentLinkedQueue<ImageRequest>()
    private var posting = false
    private var recovering = false

    fun suspendDelivery() {
        recovering = true
    }

    fun sync(specs: List<ImageDemandSpec>): Boolean {
        // Covered routes and closed dialogs keep their mounts but leave the demand list.
        active.values.removeAll {
            it.demanded = false
            val retired = !it.current(scene, recovering)
            if (retired) it.request = null
            retired
        }
        recovering = false
        for (spec in specs) {
            val node = scene.nodes[spec.nodeId] ?: continue
            if (node.kind != KIND_IMAGE || node.imageUrl != spec.url) continue
            val mount = active.getOrPut(node.id) { ImageMount(node, scene.generation) }
            mount.demanded = true
            spec.mount = mount.takeUnless { it.delivered }
            val request = mount.request ?: continue
            if (request.deferred && !mount.blocked(scene)) {
                request.deferred = false
                ready.add(request)
            }
        }
        return !posting && ready.isNotEmpty()
    }

    fun complete(request: ImageRequest, loaded: Boolean) {
        if (request.kind.compareAndSet(0, if (loaded) IMAGE_LOAD else IMAGE_ERROR)) {
            ready.add(request)
        }
    }

    fun flush() {
        if (posting || recovering) return
        while (true) {
            val request = ready.peek() ?: return
            val mount = request.mount
            if (!request.current() || mount.delivered || !mount.current(scene)) {
                ready.remove()
                continue
            }
            // Hold this outcome without blocking its siblings.
            if (mount.blocked(scene)) {
                request.deferred = true
                ready.remove()
                continue
            }
            posting = true
            post(scene.revision, request) { retry ->
                if (!retry) {
                    mount.delivered = true
                    ready.remove()
                }
                posting = false
                flush()
            }
            return
        }
    }
}

open class ImageTarget {
    internal var nodeId = 0
    internal var mount: ImageMount? = null
}

open class ImageEventHost {
    internal var results: ImageResults? = null

    internal fun syncTargets(specs: List<ImageDemandSpec>) = results?.sync(specs) == true
    internal fun flushTargets() = results?.flush()

    internal fun reportCached(spec: ImageDemandSpec?, key: ImageCacheKey?, loaded: Boolean): Boolean {
        val request = spec?.mount?.target(key, cachedFailure = !loaded) ?: return false
        results?.complete(request, loaded)
        return true
    }

    internal fun finishFlight(flight: ImageStore.Flight): Boolean = synchronized(flight) {
        flight.completed = true
        if (flight.cancelled) return false
        flight.report(results ?: return false)
    }
}

internal open class FlightTargets {
    private var listeners: MutableMap<ImageMount, ImageRequest>? = null
    private val decoded = HashSet<ImageCacheKey>()

    internal fun listen(spec: ImageDemandSpec?, key: ImageCacheKey) {
        val request = spec?.mount?.target(key) ?: return
        val targets = listeners ?: LinkedHashMap<ImageMount, ImageRequest>().also { listeners = it }
        targets[request.mount] = request
    }

    // A listener can join the flight after its size has decoded.
    internal fun decoded(key: ImageCacheKey) {
        decoded.add(key)
    }

    internal fun report(results: ImageResults): Boolean {
        val targets = listeners ?: return false
        listeners = null
        for (request in targets.values) results.complete(request, request.key in decoded)
        return true
    }
}
