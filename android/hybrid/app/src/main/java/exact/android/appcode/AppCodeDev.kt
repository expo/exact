package exact.android

import android.content.Context
import java.io.File

internal const val APP_CODE = true
internal const val APP_CODE_DEV = true

internal object AppCodeNative {
    @JvmStatic external fun install(
        handle: Long,
        path: String?,
        classLoader: ClassLoader,
        waker: AuthFenceWaker,
        nowMs: Long,
    ): Boolean

    @JvmStatic external fun wake(handle: Long, nowMs: Long): Boolean
}

internal fun installAppCode(handle: Long, context: Context, waker: AuthFenceWaker, nowMs: Long) {
    val path = stageDevLibrary(context)
    check(AppCodeNative.install(handle, path, context.classLoader, waker, nowMs)) {
        "Could not load app.rs library"
    }
}

internal fun wakeAppCode(handle: Long, nowMs: Long): Boolean = AppCodeNative.wake(handle, nowMs)

private fun devLibraryPointer(context: Context): File? {
    val extRoot = context.getExternalFilesDir(null) ?: return null
    return File(File(extRoot, "exact-app-code"), "current")
}

/**
 * Stages an updated development library into app-private `codeCacheDir` under a new filename
 * marked read-only (`0400`) before `dlopen` (Android 17 DCL).
 */
internal fun stageDevLibrary(context: Context): String? {
    val current = devLibraryPointer(context) ?: return null
    if (!current.isFile) return null
    val name = current.readText().trim()
    if (name.isEmpty() || '/' in name || '\\' in name || name == "." || name == "..") return null
    val src = File(current.parentFile, name)
    if (!src.isFile) return null
    val cacheDir = File(context.codeCacheDir, "exact-app-code")
    cacheDir.mkdirs()
    val target = File(cacheDir, name)
    if (!target.isFile) {
        val tmp = File(cacheDir, "$name.tmp")
        tmp.delete()
        src.inputStream().use { input ->
            tmp.outputStream().use { output -> input.copyTo(output) }
        }
        tmp.setReadable(false, false)
        tmp.setReadable(true, true)
        tmp.setWritable(false, false)
        check(tmp.setReadOnly() && !tmp.canWrite()) {
            "Could not mark app.rs library read-only"
        }
        check(tmp.renameTo(target)) {
            "Could not place app.rs library at ${target.absolutePath}"
        }
    }
    cacheDir.listFiles()?.forEach { old ->
        if (old.name != name) old.delete()
    }
    return target.absolutePath
}

internal fun loadDevNav(context: Context): ByteArray? {
    val dst = File(context.filesDir, "exact-dev-nav")
    val current = devLibraryPointer(context)
    if (current == null || !current.isFile) {
        dst.delete()
        return null
    }
    return if (dst.isFile) {
        runCatching { dst.readBytes() }.getOrNull()?.takeIf { it.isNotEmpty() }
    } else {
        null
    }
}

internal fun saveDevNav(context: Context, handle: Long) {
    val bytes = try {
        Native.exportNav(handle)
    } catch (_: UnsatisfiedLinkError) {
        return
    } ?: return
    if (bytes.isEmpty()) return
    val dst = File(context.filesDir, "exact-dev-nav")
    if (
        dst.isFile &&
        dst.length() == bytes.size.toLong() &&
        runCatching { dst.readBytes().contentEquals(bytes) }.getOrDefault(false)
    ) {
        return
    }
    val tmp = File(context.filesDir, "exact-dev-nav.tmp")
    runCatching {
        tmp.writeBytes(bytes)
        tmp.renameTo(dst)
    }
}
