package exact.android

import android.content.ContextWrapper
import android.graphics.Bitmap
import exact.android.images.IMAGE_LOAD
import exact.android.images.ImageResults
import exact.android.images.ImageStore
import exact.android.images.shrunk
import exact.android.images.shrunkSide
import java.awt.image.BufferedImage
import java.io.ByteArrayOutputStream
import java.io.File
import java.nio.file.Files
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import javax.imageio.ImageIO

/** A page of many screens, with more pictures than the cache has room for. */
internal object ImageRoomTest {
    private const val SIDE = 1024
    /** The uniform renderer has room for twice the pixels, and at this size has each picture as its file has it. */
    private const val FILE_SIDE = 1440
    private const val PICTURES = 20

    fun run() {
        // The cache has to know the size of a picture before it is decoded.
        for (side in listOf(96, 191, 192, 777, 1500)) for (target in listOf(96, 333)) {
            if (side < target) continue
            val shrunk = Bitmap.createBitmap(side, side, Bitmap.Config.ARGB_8888).shrunk(target, target, exact = false)
            check(shrunk.width == shrunkSide("image/png", side, target)) { "$side for $target became ${shrunk.width}" }
        }
        val root = Files.createTempDirectory("image-room").toFile()
        val context = object : ContextWrapper(null) {
            override fun getCacheDir(): File = root
            override fun getFilesDir(): File = File(root, "files")
        }
        val photo = ByteArrayOutputStream().also {
            ImageIO.write(BufferedImage(FILE_SIDE, FILE_SIDE, BufferedImage.TYPE_INT_RGB), "png", it)
        }.toByteArray()
        val asked = ConcurrentHashMap<String, Int>()
        val replied = AtomicInteger()
        val transport = HttpTransport(object : HttpBackend {
            override fun execute(
                method: String, url: String, headers: List<Pair<String, String>>, body: ByteArray,
                maxBytes: Int, priority: Int, onDone: (HttpReply) -> Unit,
            ): HttpCallHandle {
                asked.merge(url, 1, Int::plus)
                onDone(HttpReply(200, listOf("Cache-Control" to "max-age=600"), photo))
                replied.incrementAndGet()
                return object : HttpCallHandle {
                    override fun cancel() {}
                }
            }
        }, false)
        val ready = LinkedBlockingQueue<Unit>()
        val store = ImageStore(context, context.assets, transport, { it }) { ready.add(Unit) }
        try {
            val scene = SceneState()
            val loads = HashSet<Int>()
            store.results = ImageResults(scene) { _, request, settle ->
                check(request.kind.get() == IMAGE_LOAD && loads.add(request.mount.id))
                settle(false)
            }
            val page = SceneNode(100).apply {
                flags = FLAG_SCROLLS
                width = SIDE.toFloat()
            }
            scene.nodes[page.id] = page
            scene.scrollableIds.add(page.id)
            fun url(id: Int) = "https://images.example.test/$id.png"
            for (id in 1..PICTURES) {
                scene.nodes[id] = SceneNode(id).apply {
                    kind = KIND_IMAGE
                    parentId = page.id
                    y = (id - 1f) * SIDE
                    width = SIDE.toFloat()
                    height = SIDE.toFloat()
                    imageUrl = url(id)
                }
                scene.imageNodesByUrl[url(id)] = linkedSetOf(id)
            }
            scene.revision = 1
            /** How many pictures the screen has room for. */
            var screen = 1
            /** Shows the page as its pictures arrive, and returns those whose pixels did. */
            fun show(): List<Int> {
                page.height = screen.toFloat() * SIDE
                val arrived = ArrayList<String>()
                do {
                    syncSceneImageDemands(scene, store, 1f, page.width, page.height)
                    store.drainReadyUrls(arrived)
                } while (ready.poll(1, TimeUnit.SECONDS) != null)
                return arrived.map { it.substringAfterLast('/').removeSuffix(".png").toInt() }
            }
            fun here() = (1..PICTURES).filter { id ->
                var here = false
                store.looking { here = store.getUnlessGiven(url(id), SIDE, SIDE, FIT_FILL, asks = false) != null }
                here
            }
            check(show().sorted() == listOf(1, 2, 3, 4)) { "within two screens ${here()}" }
            check(loads == (1..PICTURES).toSet()) { "a picture that was not decoded had no load: $loads" }
            check(asked.size == PICTURES && asked.values.all { it == 1 }) { "$asked" }
            check(show().isEmpty()) { "the page at rest decoded a picture again" }
            page.scrollY = SIDE.toFloat()
            check(show() == listOf(5)) { "after a scroll by a screen ${here()}" }
            // A drag can show the last one without a scroll.
            scene.nodes.getValue(PICTURES).gestureSpec = "pan"
            scene.revision++
            check(show() == listOf(PICTURES)) { "one that can move ${here()}" }
            scene.nodes.getValue(PICTURES).gestureSpec = ""

            // The cache has room for eight of the twelve that are within two screens of this one.
            screen = 4
            page.scrollY = 0f
            scene.revision++
            val first = (1..8).toList()
            check(show().sorted() == listOf(6, 7, 8) && here() == first) { "at the start ${here()}" }
            store.evicted { false }

            page.scrollY = 0.2f * SIDE
            check(show().isEmpty()) { "a short scroll chose other pictures" }
            page.scrollY = (PICTURES - 1f) * SIDE
            val last = (PICTURES - 7..PICTURES).toList()
            check(show().sorted() == last && here() == last) { "at the end ${here()}" }
            check(asked.values.all { it == 1 }) { "a decode asked the server again: $asked" }
            val gone = HashSet<String>()
            store.evicted(gone::add)
            check(!UNIFORM || gone == first.map(::url).toSet()) { "the renderer keeps what the cache dropped: $gone" }

            // Twelve on the screen at once need more room than the cache has otherwise.
            page.scrollY = 0f
            for (id in 1..12) scene.nodes.getValue(id).y = 0f
            scene.revision++
            check(show().sorted() == (1..12).toList() && here() == (1..12).toList()) { "all on the screen ${here()}" }
            check(show().isEmpty())
        } finally {
            store.shutdown()
            transport.shutdown()
            root.deleteRecursively()
        }
    }
}
