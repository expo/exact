package exact.android

import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
import android.util.Log
import exact.android.images.AppFiles
import java.io.File
import java.nio.channels.FileChannel
import java.nio.file.Files
import java.nio.file.LinkOption
import java.nio.file.Path
import java.nio.file.StandardOpenOption
import java.util.UUID
import kotlin.concurrent.thread

internal const val SHOW_FILES = true

private const val LIMIT = 16L shl 20
private const val DAY_MS = 86_400_000L

/** The name that the viewer shows. It keeps the file's extension, which decides the viewer. */
internal fun shownName(title: String, file: String): String {
    val plain = title.filter { !it.isISOControl() && it != '/' && it != '\\' }
    val name = plain.trim { it == ' ' || it == '.' }.take(80).dropLastWhile(Char::isHighSurrogate)
    if (name.isEmpty()) return file
    val extension = file.substringAfterLast('.', "")
    return if (extension.isEmpty() || name.endsWith(".$extension", ignoreCase = true)) name else "$name.$extension"
}

/** Copies a whole file of the app. A file that another writer changes meanwhile is refused. */
private fun copy(source: Path, target: File) {
    FileChannel.open(source, StandardOpenOption.READ, LinkOption.NOFOLLOW_LINKS).use { from ->
        val changed = { Files.getLastModifiedTime(source, LinkOption.NOFOLLOW_LINKS) }
        val before = changed()
        val size = from.size()
        check(size <= LIMIT)
        target.outputStream().channel.use { to ->
            var copied = 0L
            while (copied < size) {
                val count = from.transferTo(copied, size - copied, to)
                check(count > 0)
                copied += count
            }
        }
        check(from.size() == size && changed() == before)
    }
}

/** Use a private folder outside the three app:/ roots. No viewer can write to the app's own file. */
private fun ExactActivity.copyToShow(path: String, title: String): File {
    check(showFileGrants.any { path == it || path.startsWith("$it/") })
    val source = checkNotNull(AppFiles.forApp(filesDir, cacheDir).path(path))
    val root = File(cacheDir, "exact-show")
    // Android does not say when a viewer closes, so an earlier copy stays for a day.
    val expired = System.currentTimeMillis() - DAY_MS
    root.listFiles()?.forEach { if (it.lastModified() < expired) it.deleteRecursively() }
    val folder = File(root, UUID.randomUUID().toString())
    check(folder.mkdirs())
    try {
        return File(folder, shownName(title, source.fileName.toString())).also { copy(source, it) }
    } catch (failure: Throwable) {
        folder.deleteRecursively()
        throw failure
    }
}

private fun ExactActivity.openViewer(file: File) {
    val address = "content://$packageName.exact-show/${file.parentFile!!.name}/${Uri.encode(file.name)}"
    val uri = Uri.parse(address)
    val view = Intent(Intent.ACTION_VIEW)
        .setDataAndType(uri, contentResolver.getType(uri))
        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    try {
        startActivity(view)
    } catch (_: ActivityNotFoundException) {
        // The chooser says that no app can do this.
        startActivity(Intent.createChooser(view, null))
    }
}

/** The engine writes a mark, the path, NUL and the title. */
internal fun ExactActivity.showFile(entry: String, current: () -> Boolean) {
    val (path, title) = entry.substring(1).split('\u0000', limit = 2)
    preparing = true
    thread(name = "ExactShowFile") {
        val copied = runCatching { copyToShow(path, title) }
        postOwnerResult {
            val file = copied.getOrNull()
            if (file == null) {
                Log.w(
                    "Exact",
                    "showFile refused. Name a finished file of at most 16 MiB under a folder of an `fs.read` grant in app.json.",
                )
            } else if (current()) {
                try {
                    openViewer(file)
                } catch (_: RuntimeException) {
                    Log.w("Exact", "Android refused to show the file.")
                }
            } else {
                thread(name = "ExactShowFileCleanup") { file.parentFile?.deleteRecursively() }
            }
            finishLaunch()
        }
    }
}
