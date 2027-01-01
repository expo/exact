package exact.local.image_cache

import exact.android.ExactModuleContext
import java.io.File
import kotlin.concurrent.thread
import kotlin.coroutines.resume
import kotlin.coroutines.suspendCoroutine

/**
 * Removes the pictures that the app keeps on disk, and returns their size in bytes. A picture on
 * the screen stays there.
 */
suspend fun clearImageCache(context: ExactModuleContext): Double {
    val caches = context.androidContext?.cacheDir ?: return 0.0
    return suspendCoroutine { reply ->
        thread(name = "Clear image cache") { reply.resume(clear(caches)) }
    }
}

/** Exact keeps each picture in a file of its own, in one folder for each account. */
private fun clear(caches: File): Double =
    File(caches, "exact-image-cache").walk()
        .filter { it.isFile && it.extension == "exic" }
        .sumOf { file ->
            val size = file.length()
            if (file.delete()) size.toDouble() else 0.0
        }
