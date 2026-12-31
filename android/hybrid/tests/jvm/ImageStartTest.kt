package exact.android

import android.content.ComponentCallbacks2.TRIM_MEMORY_UI_HIDDEN
import android.content.Context
import android.content.ContextWrapper
import exact.android.images.ImageDemandSpec
import exact.android.images.ImageDiskCache
import exact.android.images.ImageStore
import java.awt.image.BufferedImage
import java.io.ByteArrayOutputStream
import java.io.File
import java.nio.file.Files
import java.util.Collections
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import javax.imageio.ImageIO

/** The pictures that a start decodes before it has a scene (LLP 1240.003 D3.6). */
internal object ImageStartTest {
    private const val SIDE = 32
    private const val KEPT = "https://a.test/kept.png"
    private const val OTHER = "https://a.test/other.png"
    private const val STALE = "https://a.test/stale.png"
    private const val SECRET = "https://a.test/secret.png"
    private const val BELOW = "https://a.test/below.png"
    private const val BRIEF = "https://a.test/brief.png"
    private val png = ByteArrayOutputStream().also {
        ImageIO.write(BufferedImage(SIDE, SIDE, BufferedImage.TYPE_INT_RGB), "png", it)
    }.toByteArray()

    /** A process of the app, with the addresses that it asks for. */
    private class Start(root: File) {
        val asked: MutableList<String> = Collections.synchronizedList(ArrayList())
        val ready = AtomicInteger()
        private val context: Context = object : ContextWrapper(null) {
            override fun getCacheDir(): File = root
            override fun getFilesDir(): File = File(root, "files")
        }
        private val transport = HttpTransport(object : HttpBackend {
            override fun execute(
                method: String, url: String, headers: List<Pair<String, String>>, body: ByteArray,
                maxBytes: Int, priority: Int, onDone: (HttpReply) -> Unit,
            ): HttpCallHandle {
                asked += url
                val policy = when (url) {
                    STALE -> "max-age=0, stale-while-revalidate=600"
                    SECRET -> "no-store"
                    BRIEF -> "max-age=1"
                    else -> "max-age=600"
                }
                onDone(HttpReply(200, listOf("Cache-Control" to policy), png))
                return object : HttpCallHandle {
                    override fun cancel() {}
                }
            }
        }, false)
        val store = ImageStore(context, context.assets, transport, { it }) { ready.incrementAndGet() }

        fun isHere(url: String): Boolean {
            var here = false
            store.looking { here = store.getUnlessGiven(url, SIDE, SIDE, FIT_FILL, asks = false) != null }
            return here
        }

        /** Shows a scene with these pictures, those in [below] beneath the screen. */
        fun show(vararg urls: String, side: Int = SIDE, below: String = "") = store.syncSceneNodes(
            urls.map { url ->
                ImageDemandSpec(url, side, side, FIT_FILL, HTTP_PRIORITY_HIGH).also { if (url == below) it.away = 900f }
            },
            1L,
        )
    }

    /** Waits until [done], and then long enough for what must not happen. */
    private fun settle(what: String = "", done: () -> Boolean = { true }) {
        val end = System.nanoTime() + TimeUnit.SECONDS.toNanos(10)
        while (!done()) {
            check(System.nanoTime() < end) { what }
            Thread.sleep(5)
        }
        Thread.sleep(200)
    }

    private fun start(root: File, block: Start.() -> Unit) = Start(root).run {
        try {
            block()
        } finally {
            store.shutdown()
        }
    }

    private fun check(root: File, files: ImageDiskCache) {
        fun kept() = files.first().map { it.url }
        /** Shows these pictures at a start and leaves the app, until the next start is to expect as many as [keeps]. */
        fun leave(vararg urls: String, side: Int = SIDE, below: String = "", hides: Boolean = true, keeps: Int) {
            start(root) {
                store.expect()
                show(*urls, side = side, below = below)
                settle("stores the pictures") { urls.all { it == SECRET || files.get(it) != null } }
                if (hides) store.onTrimMemory(TRIM_MEMORY_UI_HIDDEN)
            }
            settle("does not keep $keeps of ${urls.size}") { kept().size == keeps }
        }
        start(root) {
            store.expect()
            settle()
            check(asked.isEmpty()) { "the first start asked for $asked" }
        }
        leave(KEPT, OTHER, STALE, SECRET, BELOW, below = BELOW, keeps = 3)
        check(kept() == listOf(KEPT, OTHER, STALE)) { "kept ${kept()}" }
        start(root) {
            store.expect()
            settle("decodes before the scene") { isHere(KEPT) && isHere(OTHER) }
            check(!isHere(STALE) && asked.isEmpty()) { "asked for $asked before the scene" }
            check(ready.get() == 0) { "announced a picture that no scene shows" }
            show(KEPT, STALE)
            check(isHere(KEPT) && !isHere(OTHER)) { "after the first scene" }
            settle("the scene gets what it lacks") { isHere(STALE) }
            check(asked == listOf(STALE)) { "the scene asked for $asked" }
            check(kept().size == 3) { "the list changed while the app is on the screen" }
        }
        // The scene takes over what is on its way.
        start(root) {
            store.expect()
            show(KEPT, STALE, OTHER)
            settle("the scene has all") { isHere(KEPT) && isHere(STALE) && isHere(OTHER) }
            check(asked == listOf(STALE)) { "asked for $asked" }
        }
        // A file that is gone is not downloaded before a scene names it.
        root.walk().filter { it.extension == "exic" }.forEach { it.delete() }
        start(root) {
            store.expect()
            settle()
            check(!isHere(KEPT) && asked.isEmpty()) { "asked for $asked, which is gone" }
            show(KEPT)
            settle("the scene has it") { isHere(KEPT) }
        }
        // One that was expected and not shown is as old as it is.
        leave(BRIEF, KEPT, hides = false, keeps = 2)
        start(root) {
            store.expect()
            settle("decodes before the scene") { isHere(KEPT) }
            show(KEPT)
            Thread.sleep(1_100)
            show(KEPT, BRIEF)
            settle("the scene has both") { isHere(BRIEF) }
            check(asked == listOf(BRIEF)) { "asked for $asked" }
        }
        settle("keeps the picture of that start") { kept() == listOf(KEPT) }
        // Only a window that expects pictures keeps some.
        start(root) {
            show(OTHER)
            settle("the scene has it") { isHere(OTHER) }
        }
        settle()
        check(kept() == listOf(KEPT)) { "another window kept ${kept()}" }
        val many = Array(40) { "https://a.test/$it.png" }
        leave(*many, *many, keeps = 16)
        leave(KEPT, side = 0, keeps = 0)
        // Each takes 4 MiB, and a start has half the room of the cache.
        val room = (Runtime.getRuntime().maxMemory() / 8).coerceIn(12L shl 20, 32L shl 20) / 2
        leave(*many, side = 1024, keeps = (room shr 22).toInt())
        leave(keeps = 0)
    }

    @JvmStatic
    fun main(args: Array<String>) {
        val root = Files.createTempDirectory("image-start").toFile()
        val files = ImageDiskCache(root)
        try {
            check(root, files)
        } finally {
            files.shutdown()
            root.deleteRecursively()
        }
    }
}
