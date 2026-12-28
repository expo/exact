package exact.modules.exact_photos

import android.content.ContentResolver
import android.net.Uri
import android.provider.OpenableColumns
import java.io.File

data class ExactPhotoPickPolicy(
    val maxCount: Int = 16,
    val maxBytesPerItem: Long = 50L * 1024L * 1024L,
    val allowImages: Boolean = true,
    val allowVideos: Boolean = true,
) {
    val boundedMaxCount: Int = maxCount.coerceIn(1, 64)
}

internal class PhotoSelection(private val resolver: ContentResolver, private val policy: ExactPhotoPickPolicy) {
    data class Info(val mime: String, val kind: String)

    fun inspect(uri: Uri): Info {
        validateMediaUri(uri)
        val mime = requireNotNull(resolver.getType(uri)) { "Missing media type" }.trim().lowercase()
        val kind = validateMime(mime)
        val declared = querySize(uri)
        require(declared <= policy.maxBytesPerItem) {
            "attachment size $declared exceeds ${policy.maxBytesPerItem}"
        }
        return Info(mime, kind)
    }

    private fun validateMediaUri(uri: Uri) {
        val raw = uri.toString()
        require(
            !raw.contains("..") &&
                !raw.contains('?') &&
                !raw.contains('#') &&
                !raw.contains('\\') &&
                !raw.contains('%') &&
                raw.none { it.code < 0x20 || it.code == 0x7f || it.isWhitespace() },
        ) {
            "unsafe media URI"
        }
        // Mirrors Rust `validate_android_media_uri` segment for segment.
        val images = "content://media/external/images/media/"
        val videos = "content://media/external/video/media/"
        val picker = "content://media/picker/"
        val content = "content://media/picker_get_content/"
        require(
            raw.startsWith(images) && isDigits(raw.removePrefix(images)) ||
                raw.startsWith(videos) && isDigits(raw.removePrefix(videos)) ||
                raw.startsWith(picker) && isPickerPath(raw.removePrefix(picker)) ||
                raw.startsWith(content) && isPickerPath(raw.removePrefix(content)),
        ) { "untrusted content URI refused" }
    }

    private fun isDigits(s: String): Boolean = s.isNotEmpty() && s.all { it in '0'..'9' }

    // The system media authority wraps an opaque provider authority and item ID.
    private fun isPickerPath(rest: String): Boolean {
        val segs = rest.split('/')
        return segs.size == 4 &&
            isDigits(segs[0]) &&
            segs[1].isNotEmpty() &&
            segs[2] == "media" &&
            segs[3].isNotEmpty()
    }

    private fun validateMime(mime: String): String {
        val images = setOf("image/jpeg", "image/png", "image/webp", "image/heic", "image/heif", "image/gif")
        val videos = setOf("video/mp4", "video/quicktime", "video/webm")
        return when {
            policy.allowImages && mime in images -> "image"
            policy.allowVideos && mime in videos -> "video"
            else -> throw IllegalArgumentException("unsupported MIME type: $mime")
        }
    }

    /** Copies in fixed chunks and stops as soon as the item passes its byte cap or the session ends. */
    fun copyBounded(uri: Uri, dest: File, current: () -> Boolean): Long {
        val input = resolver.openInputStream(uri)
            ?: throw IllegalStateException("unable to open media stream")
        var total = 0L
        input.use { source ->
            dest.outputStream().use { sink ->
                val buffer = ByteArray(64 * 1024)
                while (true) {
                    check(current() && !Thread.currentThread().isInterrupted) { "Destroyed or cancelled" }
                    val n = source.read(buffer)
                    if (n < 0) break
                    total += n
                    require(total <= policy.maxBytesPerItem) {
                        "attachment exceeds ${policy.maxBytesPerItem} bytes"
                    }
                    sink.write(buffer, 0, n)
                }
            }
        }
        require(total >= 1) { "attachment is empty" }
        return total
    }

    private fun querySize(uri: Uri): Long {
        resolver.query(uri, arrayOf(OpenableColumns.SIZE), null, null, null)?.use { c ->
            if (c.moveToFirst()) {
                val idx = c.getColumnIndex(OpenableColumns.SIZE)
                if (idx >= 0) return c.getLong(idx)
            }
        }
        return 0L
    }
}
