package exact.android

import android.content.Context
import java.io.File

internal const val APP_CODE_DEV = true

/**
 * The library of the last edit. `exact dev` writes each one under a new name and read-only, which
 * Android requires of code that an app loads, and names it in `current`. Only this app and the
 * shell of a debuggable app reach the folder. Android empties it as it installs another APK.
 */
internal fun editedAppCode(context: Context): String? {
    val folder = File(context.codeCacheDir, "exact-app-code")
    val current = File(folder, "current")
    if (!current.isFile) return null
    // Android can clear the folder in part when storage runs out.
    return File(folder, current.readText().trim()).takeIf { it.isFile }?.path
}

/**
 * Returns the native library path (null to open the APK's own library) and class loader for
 * `AppCodeNative.install`. A `.dex` edit loads edited `app.kt` classes child-first via
 * `dalvik.system.PathClassLoader` while delegating runtime and `exact.app` SDK classes to the
 * APK's class loader.
 */
internal fun editedAppCodeLoader(context: Context): Pair<String?, ClassLoader> {
    val edited = editedAppCode(context) ?: return Pair(null, context.classLoader)
    if (edited.endsWith(".dex")) {
        val filter = FilteringParent(context.classLoader)
        val loader = Class.forName("dalvik.system.PathClassLoader")
            .getConstructor(String::class.java, ClassLoader::class.java)
            .newInstance(edited, filter) as ClassLoader
        return Pair(null, loader)
    }
    return Pair(edited, context.classLoader)
}

private class FilteringParent(parent: ClassLoader) : ClassLoader(parent) {
    override fun loadClass(name: String, resolve: Boolean): Class<*> {
        val allowed =
            name.startsWith("java.")
                || name.startsWith("javax.")
                || name.startsWith("android.")
                || name.startsWith("dalvik.")
                || name.startsWith("kotlin.")
                || name.startsWith("exact.android.")
                || (name.startsWith("exact.app.") && !name.endsWith("ExactAppEntry"))
        if (!allowed) {
            throw ClassNotFoundException(name)
        }
        return super.loadClass(name, resolve)
    }
}

internal fun keptPage(context: Context): PageSlot? = PageSlot(context)

/** `exact dev` ends the process without a callback, so each new page is written at once. */
internal class PageSlot(context: Context) {
    // An activity has no folder while it is constructed.
    private val file by lazy { File(context.filesDir, "exact-dev-page") }
    private var written: ByteArray? = null

    fun read(): ByteArray? = if (file.isFile) file.readBytes() else null

    fun write(handle: Long) {
        val page = Native.exportNav(handle) ?: return
        if (written.contentEquals(page)) return
        val next = File(file.path + ".next")
        next.writeBytes(page)
        if (next.renameTo(file)) written = page
    }
}
