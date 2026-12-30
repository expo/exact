package exact.android

import android.content.ContentResolver
import android.net.Uri
import android.provider.DocumentsContract as Docs
import android.provider.DocumentsContract.Document
import android.webkit.MimeTypeMap
import java.io.IOException

internal const val FOLDER = 512

private class FolderOverflow : IOException()
internal fun Throwable.isFolderOverflow() = this is FolderOverflow

/** Count matches before opening any stream. Document IDs are opaque, even on local storage. */
internal fun ContentResolver.folderFiles(tree: Uri, accept: FileAccept): List<PickSource> {
    val root = Docs.getTreeDocumentId(tree)
    val name = displayName(Docs.buildDocumentUriUsingTree(tree, root))
    val pending = ArrayDeque<Pair<String, String>>()
    pending.add(root to (leaf(name) ?: throw IOException("Missing folder name")))
    val seen = hashSetOf(root)
    val files = ArrayList<PickSource>()
    val columns = arrayOf(Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME, Document.COLUMN_MIME_TYPE)
    while (pending.isNotEmpty()) {
        val (parent, path) = pending.removeLast()
        val uri = Docs.buildChildDocumentsUriUsingTree(tree, parent)
        val cursor = query(uri, columns, null, null, null) ?: throw IOException("Cannot list folder")
        cursor.use {
            val key = it.getColumnIndexOrThrow(Document.COLUMN_DOCUMENT_ID)
            val title = it.getColumnIndexOrThrow(Document.COLUMN_DISPLAY_NAME)
            val type = it.getColumnIndexOrThrow(Document.COLUMN_MIME_TYPE)
            while (it.moveToNext()) {
                val id = it.getString(key) ?: throw IOException("Missing document ID")
                val child = leaf(it.getString(title)) ?: "file"
                val mime = it.getString(type).orEmpty().ifBlank {
                    MimeTypeMap.getSingleton().getMimeTypeFromExtension(child.substringAfterLast('.', "").lowercase())
                        ?: "application/octet-stream"
                }
                if (mime == Document.MIME_TYPE_DIR) {
                    if (seen.add(id)) pending.add(id to "$path/$child")
                } else if (accept.takes(child, mime)) {
                    if (files.size == 10_000) throw FolderOverflow()
                    files.add(PickSource(Docs.buildDocumentUriUsingTree(tree, id), "$path/$child", mime))
                }
            }
            val extras = it.extras
            if (extras?.getBoolean(Docs.EXTRA_LOADING) == true || !extras?.getString(Docs.EXTRA_ERROR).isNullOrEmpty()) {
                throw IOException("Incomplete folder listing")
            }
        }
    }
    return files.apply { sortBy { it.path } }
}
