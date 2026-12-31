package exact.android

import android.content.Context
import android.content.ContextWrapper
import exact.android.images.ImageDiskCache
import exact.android.images.ImageStore
import java.awt.image.BufferedImage
import java.io.ByteArrayOutputStream
import java.io.File
import java.nio.file.Files
import java.util.Collections
import java.util.concurrent.CountDownLatch
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import javax.imageio.ImageIO

/** A picture whose address redirects (LLP 1240.003 D1). */
internal object ImageRedirectTest {
    private val png = ByteArrayOutputStream().also {
        ImageIO.write(BufferedImage(40, 30, BufferedImage.TYPE_INT_RGB), "png", it)
    }.toByteArray()

    /** Leads on to the address in `to`, and answers any other request with a picture. */
    private class Redirects : HttpBackend {
        val asked: MutableList<String> = Collections.synchronizedList(ArrayList())

        val answered = CountDownLatch(1)
        val validators = ArrayList<Map<String, String>>()

        override fun execute(
            method: String,
            url: String,
            headers: List<Pair<String, String>>,
            body: ByteArray,
            maxBytes: Int,
            priority: Int,
            onDone: (HttpReply) -> Unit,
        ): HttpCallHandle {
            validators.add(headers.filter { it.first.startsWith("If-") }.toMap())
            asked += url
            val next = when {
                url.endsWith("/return") && asked.size == 1 -> "https://a.test/back"
                url.endsWith("/back") -> "https://a.test/return"
                "?to=" in url -> url.substringAfter("?to=")
                "/loop/" in url -> "https://a.test/loop/${url.substringAfterLast('/').toInt() + 1}"
                else -> null
            }
            val fresh = listOf("Cache-Control" to "max-age=600")
            onDone(if (next == null) HttpReply(200, fresh, png) else HttpReply(0, emptyList(), null, redirect = next))
            answered.countDown()
            return object : HttpCallHandle {
                override fun cancel() {}
            }
        }
    }

    /** The addresses that a new process asks for to show [url], and whether it shows it. */
    private fun show(
        root: File,
        url: String,
        backend: Redirects = Redirects(),
        background: Boolean = false,
        address: (String) -> String = { it },
    ): Pair<List<String>, Boolean> {
        val context: Context = object : ContextWrapper(null) {
            override fun getCacheDir(): File = root
            override fun getFilesDir(): File = File(root, "files")
        }
        val transport = HttpTransport(backend, false)
        val ready = LinkedBlockingQueue<Unit>()
        val store = ImageStore(context, context.assets, transport, address) { ready.add(Unit) }
        try {
            store.getOrFetch(url, 32, 32)
            val delivered = ready.poll(if (backend.asked.isEmpty()) 5 else 2, TimeUnit.SECONDS) != null
            if (background) check(backend.answered.await(5, TimeUnit.SECONDS))
            val bitmap = if (delivered) store.getOrFetch(url, 32, 32) else null
            if (bitmap != null && backend.asked.size > 1) {
                store.give(url)
                check(store.getOrFetch(url, 32, 32) === bitmap) { "gave away a picture without a disk copy" }
            }
            return backend.asked.toList() to (bitmap != null)
        } finally {
            store.shutdown()
            transport.shutdown()
        }
    }

    @JvmStatic
    fun main(args: Array<String>) {
        val root = Files.createTempDirectory("image-redirect").toFile()
        try {
            val far = "https://b.test/photo.png"
            val moved = "https://a.test/cover?to=$far"
            // The second process asks again, because the redirect can lead elsewhere by then.
            repeat(2) { check(show(root, moved) == listOf(moved, far) to true) { "redirect $it" } }
            check(show(root, far) == listOf(far) to true)
            val start = "https://a.test/return"
            repeat(2) { check(show(root, start) == listOf(start, "https://a.test/back", start) to true) }
            val cache = ImageDiskCache(root)
            try {
                val swr = "https://a.test/background?to=$far"
                val policy = "max-age=0, stale-while-revalidate=600"
                cache.storeAsync(swr, listOf("Cache-Control" to policy, "ETag" to "old"), png)
                check(cache.awaitIdle())
                val background = Redirects()
                check(show(root, swr, background, background = true) == listOf(swr) to true)
                check(background.validators.single()["If-None-Match"] == "old")
                check(cache.get(swr)!!.meta.maxAgeMs == 0L)
                val stale = listOf("Cache-Control" to "max-age=0", "ETag" to "tag", "Last-Modified" to "date")
                cache.storeAsync(moved, stale, png)
                check(cache.awaitIdle())
                val backend = Redirects()
                check(show(root, moved, backend) == listOf(moved, far) to true)
                check(backend.validators.first() == mapOf("If-None-Match" to "tag", "If-Modified-Since" to "date"))
                check(backend.validators.last().isEmpty()) { "validators followed the redirect" }
            } finally {
                cache.shutdown()
            }
            val origins = ExactPreloadCache { "https://b.test\nhttps://dev.test".byteInputStream() }
            val rewritten = show(root, moved, address = origins::rewriteOrigin)
            check(rewritten == listOf(moved, "https://dev.test/photo.png") to true)
            val downgrade = show(root, moved) { if (it == far) "http://dev.test/photo.png" else it }
            check(downgrade == listOf(moved) to false)
            val invalid = "https://a.test/cover?to=https:///path"
            check(show(root, invalid) == listOf(invalid) to false) { "followed a hostless URL" }
            val plain = "https://a.test/cover?to=http://b.test/photo.png"
            check(show(root, plain) == listOf(plain) to false) { "a redirect left https" }
            val (asked, shown) = show(root, "https://a.test/loop/0")
            check(asked == (0..5).map { "https://a.test/loop/$it" } && !shown) { "$asked" }
        } finally {
            root.deleteRecursively()
        }
    }
}
