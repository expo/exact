package exact.android.images

import android.util.Size
import java.util.concurrent.ConcurrentHashMap

internal const val LOAD_SIZES = true

/** The size of each mounted source, which its `load` event carries. A result can wait behind a covered route. */
internal open class LoadSizes {
    private val loaded = ConcurrentHashMap<String, Size>()

    fun measured(url: String, natural: Size) {
        loaded[url] = natural
    }

    fun retain(urls: Set<String>) {
        loaded.keys.retainAll(urls)
    }

    operator fun get(url: String) = loaded[url]
}

/** `width,height` in the file's upright pixels, or nothing for a symbol. */
internal fun ImageStore.loadSize(url: String?): String {
    val size = url?.let { sizes?.get(it) } ?: return ""
    return "${size.width},${size.height}"
}
