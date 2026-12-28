package android.content

import android.net.Uri
import java.io.InputStream
import java.nio.file.Files

class Clip(val items: List<Uri>) {
    val itemCount = items.size
    class Item(val uri: Uri)
    fun getItemAt(index: Int) = Item(items[index])
}

class Intent(val action: String) {
    companion object {
        const val ACTION_PICK = "android.intent.action.PICK"
        const val EXTRA_MIME_TYPES = "types"
    }
    var clipData: Clip? = null
    var data: Uri? = null
    fun resolveActivity(pm: PackageManager) =
        if (if (action == ACTION_PICK) pm.gallery else pm.picker) "handler" else null
    fun setType(value: String) = this
    fun putExtra(name: String, value: Any) = this
}

class PackageManager {
    var picker = true
    var gallery = true
}

class Cursor : AutoCloseable {
    fun moveToFirst() = true
    fun getColumnIndex(column: String) = 0
    fun getLong(index: Int) = 0L
    override fun close() {}
}

class ContentResolver {
    var stream: (Uri) -> InputStream = { it.toString().byteInputStream() }
    fun getType(uri: Uri) = if (uri.toString().endsWith("2")) "video/mp4" else "image/png"
    fun openInputStream(uri: Uri): InputStream? = stream(uri)
    fun query(uri: Uri, columns: Array<String>, where: String?, args: Array<String>?, order: String?): Cursor? = null
}

class Context {
    val cacheDir = Files.createTempDirectory("photos").toFile()
    val contentResolver = ContentResolver()
    val packageManager = PackageManager()
}
