package exact.local.image_cache

import android.content.Context
import exact.android.ExactModuleContext
import java.nio.file.Files

suspend fun main() {
    val root = Files.createTempDirectory("image-cache").toFile()
    try {
        val context = ExactModuleContext(Context(root))
        check(clearImageCache(context) == 0.0)
        for ((path, size) in listOf(
            "exact-image-cache/public/a.exic" to 300, "exact-image-cache/someone/b.exic" to 20,
            "exact-image-cache/public/folder.exic/note" to 1,
            "exact-image-cache/public/c.tmp" to 7, "other/d.exic" to 7,
        )) {
            root.resolve(path).apply { parentFile.mkdirs() }.writeBytes(ByteArray(size))
        }
        Files.createSymbolicLink(
            root.resolve("exact-image-cache/link").toPath(), root.resolve("other").toPath(),
        )
        check(clearImageCache(context) == 320.0)
        check(clearImageCache(context) == 0.0)
        // A picture that is being written and the app's other files stay.
        for (path in listOf(
            "exact-image-cache/public/c.tmp", "other/d.exic", "exact-image-cache/public/folder.exic/note",
        )) {
            check(root.resolve(path).isFile) { path }
        }
        println("ImageCacheTest passed")
    } finally {
        root.deleteRecursively()
    }
}
