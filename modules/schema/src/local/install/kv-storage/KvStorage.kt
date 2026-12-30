package exact.local.kv_storage

import exact.android.ExactModuleContext
import java.io.File
import java.io.RandomAccessFile
import java.nio.file.Files
import java.nio.file.StandardCopyOption.ATOMIC_MOVE
import java.util.concurrent.ConcurrentHashMap

private class SessionValues : AutoCloseable {
    val map = ConcurrentHashMap<String, String>()
    override fun close() { map.clear() }
}

private fun ExactModuleContext.sessionValues() =
    service(SessionValues::class.java) { SessionValues() }.map

private val keyPattern = Regex("[A-Za-z0-9_-][A-Za-z0-9._:-]{0,190}")

// FileChannel.lock rejects overlapping locks in one VM. Serialize only this provider's sessions.
private object StoreLock

private fun File.item(key: String): File {
    val file = File(this, "$key.kv")
    require(file.canonicalFile == file && (!file.exists() || file.isFile))
    return file
}

private fun <T> persistent(context: ExactModuleContext, use: (File) -> T): T {
    val app = checkNotNull(context.androidContext).applicationContext
    val root = File(app.filesDir.canonicalFile, "source-kv")
    return synchronized(StoreLock) {
        check(root.canonicalFile == root && (root.mkdirs() || root.isDirectory))
        RandomAccessFile(File(root, ".lock"), "rw").use { lock ->
            lock.channel.lock().use { use(root) }
        }
    }
}

suspend fun getItem(context: ExactModuleContext, key: String, persistent: Boolean): String? {
    require(key.matches(keyPattern))
    if (!persistent) return context.sessionValues()[key]
    return persistent(context) { root ->
        val item = root.item(key)
        if (item.exists()) item.readText() else null
    }
}

suspend fun setItem(
    context: ExactModuleContext, key: String, value: String, persistent: Boolean
): Boolean {
    require(key.matches(keyPattern))
    if (!persistent) {
        context.sessionValues()[key] = value
        return true
    }
    return persistent(context) { root ->
        val item = root.item(key)
        val next = File.createTempFile(".next", null, root)
        try {
            next.outputStream().use { output ->
                output.write(value.toByteArray())
                output.fd.sync()
            }
            Files.move(next.toPath(), item.toPath(), ATOMIC_MOVE)
            true
        } finally {
            next.delete()
        }
    }
}

suspend fun removeItem(context: ExactModuleContext, key: String, persistent: Boolean): Boolean {
    require(key.matches(keyPattern))
    if (!persistent) return context.sessionValues().remove(key) != null
    return persistent(context) { root ->
        val item = root.item(key)
        if (!item.exists()) false else item.delete().also { check(it) }
    }
}

suspend fun listKeys(context: ExactModuleContext, prefix: String, persistent: Boolean): List<String> {
    if (!persistent) return context.sessionValues().keys.filter { it.startsWith(prefix) }.sorted()
    return persistent(context) { root ->
        checkNotNull(root.list()).mapNotNull { name ->
            if (!name.endsWith(".kv")) return@mapNotNull null
            val key = name.dropLast(3)
            key.takeIf { it.startsWith(prefix) && it.matches(keyPattern) && root.item(it).isFile }
        }.sorted()
    }
}
