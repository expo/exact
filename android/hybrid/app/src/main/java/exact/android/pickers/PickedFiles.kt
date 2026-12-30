package exact.android

import android.content.ClipDescription
import android.content.ContentResolver
import android.content.Intent
import android.net.Uri
import android.os.Process
import android.provider.OpenableColumns
import android.webkit.MimeTypeMap
import java.io.File
import java.io.IOException
import java.util.UUID
import kotlin.concurrent.thread

internal const val FILE_ERROR = 73

/** The files that an `accept` lets a person choose. */
internal class FileAccept(accept: String) {
    private val tokens = accept.split(',').map { it.trim().lowercase() }.filter { it.isNotEmpty() }
    internal val types = tokens.map {
        if (it.startsWith(".")) MimeTypeMap.getSingleton().getMimeTypeFromExtension(it.substring(1)) else it
    }

    fun mayTake(type: String): Boolean =
        type == "application/octet-stream" || takes("", type) ||
            tokens.any { it.startsWith(".") || ClipDescription.compareMimeTypes(it, type) }

    fun takes(name: String, mime: String): Boolean {
        val type = Intent.normalizeMimeType(mime)
        return tokens.isEmpty() || tokens.indices.any { i ->
            val token = tokens[i]
            (token.startsWith(".") && name.endsWith(token, ignoreCase = true)) ||
                types[i]?.let { ClipDescription.compareMimeTypes(type, it) } == true
        }
    }
}

/** A provider chooses the name, so this takes the part after any folder, without control characters. */
internal fun leaf(name: String?): String? {
    val leaf = name.orEmpty().substringAfterLast('/').filterNot(Char::isISOControl).trim()
    // Half a surrogate pair cannot reach the session. Encoding replaces it.
    return if (leaf in setOf("", ".", "..")) null else leaf.encodeToByteArray().decodeToString()
}

/** A name for the copy that `app:` URLs can hold. The index keeps two files of one name apart. */
private fun copyName(index: Int, name: String): String {
    val extension = name.substringAfterLast('.', "").take(16)
    val stem = name.removeSuffix(".$extension").take(48)
    val short = if (extension.isEmpty()) stem else "$stem.$extension"
    return "$index-${short.replace(Regex("[%\\\\]"), "_")}".encodeToByteArray().decodeToString()
}

internal class PickedFiles(val directory: File?, val caption: String, val value: String) {
    fun discard() {
        if (directory != null) thread(name = "ExactFiles") { directory.deleteRecursively() }
    }
}

internal class PickSource(val uri: Uri, val path: String, val mime: String) {
    init {
        if ('\u0000' in mime) throw IOException("Invalid media type")
    }
}

internal fun ContentResolver.displayName(uri: Uri): String? =
    query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { row ->
        if (row.moveToFirst()) row.getString(0) else null
    }

internal class RefusedFile : IOException()

internal fun ContentResolver.copyFiles(files: List<Uri>, accept: FileAccept, root: File): PickedFiles {
    val sources = files.map { uri ->
        // Another app can answer the intent. A file URI could name the app's own files.
        if (uri.scheme != ContentResolver.SCHEME_CONTENT) throw IOException("The file has no provider")
        val name = leaf(displayName(uri)) ?: "file"
        val mime = getType(uri)?.ifEmpty { null } ?: "application/octet-stream"
        val source = PickSource(uri, name, mime)
        if (!accept.takes(name, mime)) throw RefusedFile()
        source
    }
    return copySources(sources, root)
}

/** Copies every file, or throws and leaves none. [root] is the folder `app:/tmp/picked`. */
internal fun ContentResolver.copySources(files: List<PickSource>, root: File): PickedFiles {
    val process = "${Process.myPid()}-"
    // What a process left that Android ended before its window closed.
    root.listFiles()?.forEach { if (!it.name.startsWith(process)) it.deleteRecursively() }
    val directory = File(root, process + UUID.randomUUID())
    try {
        if (!directory.mkdirs()) throw IOException("Cannot make a folder for the files")
        val fields = files.flatMapIndexed { index, file ->
            val copy = File(directory, copyName(index, file.path.substringAfterLast('/')))
            val input = openInputStream(file.uri) ?: throw IOException("The provider has no file")
            val size = input.use { from -> copy.outputStream().use { from.copyTo(it) } }
            listOf("app:/tmp/picked/${directory.name}/${copy.name}", file.path, file.mime, size.toString())
        }
        val caption = files.singleOrNull()?.path?.substringAfterLast('/') ?: "${files.size} files"
        return PickedFiles(directory, caption, fields.joinToString("\u0000"))
    } catch (failure: Throwable) {
        directory.deleteRecursively()
        throw failure
    }
}
