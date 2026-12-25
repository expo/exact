package exact.android.images

import exact.android.KIND_IMAGE
import exact.android.SceneNode
import exact.android.SceneState

// ImageResults only passes these on. The real store needs Android's decoder.
internal data class ImageCacheKey(val url: String)
internal class ImageDemandSpec(val url: String) : ImageTarget()
internal class ImageStore : ImageEventHost() {
    class Flight : FlightTargets() {
        var completed = false
        var cancelled = false
    }
}

/** One picture whose pixels are cached, and the mounts whose load the app has accepted. */
internal class CachedImage(private val scene: SceneState) {
    val loads = ArrayList<Int>()
    private val results = ImageResults(scene) { _, request, settle ->
        loads += request.mount.generation
        settle(false)
    }
    private val store = ImageStore().also { it.results = results }

    fun suspend() = results.suspendDelivery()

    fun show(generation: Int) {
        scene.nodes[9] = SceneNode(9).also {
            it.kind = KIND_IMAGE
            it.generation = generation
            it.imageUrl = "assets/avatar.png"
        }
        val spec = ImageDemandSpec("assets/avatar.png").also { it.nodeId = 9 }
        store.beginTargets()
        store.demandTarget(spec, ImageCacheKey(spec.url))
        store.reportCached(spec, true)
        store.flushTargets()
    }
}
