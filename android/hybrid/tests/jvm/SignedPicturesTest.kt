package exact.android

import android.content.Context
import android.content.ContextWrapper
import exact.android.images.ImageCacheKey
import exact.android.images.ImageDiskCache
import exact.android.images.ImageStore
import java.awt.image.BufferedImage
import java.io.ByteArrayOutputStream
import java.io.File
import java.nio.file.Files
import java.util.concurrent.CompletableFuture
import java.util.concurrent.ThreadPoolExecutor
import java.util.concurrent.TimeUnit
import javax.imageio.ImageIO

internal class PictureLaunch(val files: ReleaseFiles, val pictureSession: Long)

internal val Context.delivery get() = (this as? PictureContext)?.launch ?: PictureLaunch(
    ReleaseFiles(assets).apply { update = CompletableFuture.completedFuture(null) }, 0L,
)

internal fun Context.releaseFiles() = delivery.files

internal object DeliveryNative {
    fun files(session: Long, name: String): Array<ByteArray?>? {
        check(session == 7L)
        if (name == "assets/damaged.png") return null
        return arrayOf(if (name == "assets/mark.png" || name == "ExactImages/mark.svg.png") png(0xff) else null)
    }
}

internal fun ExactActivity.releaseShown() {}
internal inline fun ExactActivity.openRelease(open: (ByteArray, String?) -> Long) =
    open(assets.open("app.plan").use { it.readBytes() }, null)

private class PictureContext(val root: File) : ContextWrapper(null) {
    override fun getCacheDir() = root
    override fun getFilesDir() = File(root, "files")

    val files = ReleaseFiles(assets).apply { update = CompletableFuture.completedFuture(emptyMap()) }
    val launch = PictureLaunch(files, 7L)
}

private fun png(rgb: Int): ByteArray {
    val image = BufferedImage(1, 1, BufferedImage.TYPE_INT_RGB)
    image.setRGB(0, 0, rgb)
    return ByteArrayOutputStream().also { ImageIO.write(image, "png", it) }.toByteArray()
}

internal object SignedPicturesTest {
    // A failed decode sends no event. Wait for the worker even in that case.
    private fun ImageStore.pool(name: String): ThreadPoolExecutor {
        val field = ImageStore::class.java.getDeclaredField(name)
        field.isAccessible = true
        return field.get(this) as ThreadPoolExecutor
    }

    private fun ImageStore.drain(name: String) {
        val workers = pool(name)
        workers.shutdown()
        check(workers.awaitTermination(10, TimeUnit.SECONDS)) { name }
    }

    @JvmStatic
    fun main(args: Array<String>) {
        val root = Files.createTempDirectory("signed-images").toFile()
        val context = PictureContext(root)
        val transport = HttpTransport({ error("unexpected network") }, false)
        val mark = "assets/mark.png"
        fun store() = ImageStore(context, context.assets, transport, { it }) {}
        fun ImageStore.pixel(url: String): Int? {
            return getOrFetch(url, 1, 1)?.getPixel(0, 0)?.and(0xffffff)
        }
        try {
            for (name in listOf("mark", "damaged", "omitted")) {
                val file = File(root, "app_assets/$name.png")
                checkNotNull(file.parentFile).mkdirs()
                file.writeBytes(png(0xff0000))
            }
            val running = store()
            try {
                for (url in listOf(mark, "assets/mark.svg", "assets/omitted.png", "assets/damaged.png")) {
                    running.getOrFetch(url, 1, 1)
                }
                running.drain("decodePool")
                check(running.pixel(mark) == 0xff) { "updated page" }
                check(running.pixel("assets/mark.svg") == 0xff) { "baked drawing" }
                check(running.pixel("assets/omitted.png") == 0xff0000) { "APK fallback" }
                check(running.pixel("assets/damaged.png") == null) { "damaged file used the APK" }
            } finally {
                running.shutdown()
            }

            val disk = ImageDiskCache(root)
            val remembered = ImageCacheKey(mark, 32, 32, 0)
            disk.keepFirst(listOf(remembered))
            check(disk.awaitIdle() && disk.first() == listOf(remembered))
            disk.shutdown()
            val next = store()
            try {
                next.expect()
                next.drain("lookupPool")
                check(next.pool("decodePool").largestPoolSize == 0) { "preloaded a picture before the window opened" }
                val windows = ReleaseWindows(context.files) {
                    context.files.update = CompletableFuture.completedFuture(null)
                }
                check(windows.open { files, _ -> if (files.update.get() == null) 7L else 0L } == 7L)
                next.getOrFetch(mark, 1, 1)
                next.drain("decodePool")
                check(next.pixel(mark) == 0xff0000) { "cached picture of refused window" }
            } finally {
                next.shutdown()
            }
        } finally {
            transport.shutdown()
            root.deleteRecursively()
        }
    }
}
