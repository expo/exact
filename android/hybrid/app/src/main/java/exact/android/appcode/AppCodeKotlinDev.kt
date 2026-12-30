package exact.android

import android.content.Context
import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder

/**
 * Kotlin (`app.kt`) development builds load edited `.dex` classes child-first and delegate every
 * other class (SDK, Kotlin stdlib, Android framework, org.json, etc.) to the APK's class loader.
 */
internal fun installEditedAppCode(
    handle: Long,
    context: Context,
    waker: AuthFenceWaker,
    nowMs: Long,
): Boolean {
    val edited = editedAppCode(context)
    if (edited != null && edited.endsWith(".dex")) {
        val loader = childFirstDexLoader(edited, context.classLoader)
        return AppCodeNative.install(handle, null, loader, waker, nowMs)
    }
    return AppCodeNative.install(handle, edited, context.classLoader, waker, nowMs)
}

internal fun childFirstDexLoader(dexPath: String, apkLoader: ClassLoader): ClassLoader {
    val dexClasses = dexClassNames(File(dexPath).readBytes())
    val parent = ChildFirstDexParent(dexClasses, apkLoader)
    return Class.forName("dalvik.system.PathClassLoader")
        .getConstructor(String::class.java, ClassLoader::class.java)
        .newInstance(dexPath, parent) as ClassLoader
}

internal class ChildFirstDexParent(
    private val dexClasses: Set<String>,
    parent: ClassLoader,
) : ClassLoader(parent) {
    override fun loadClass(name: String, resolve: Boolean): Class<*> {
        if (name in dexClasses) throw ClassNotFoundException(name)
        return super.loadClass(name, resolve)
    }
}

/**
 * Reads binary class names defined in a DEX file's `class_defs` table so edited DEX classes load
 * child-first without any package prefix allowlist.
 */
internal fun dexClassNames(bytes: ByteArray): Set<String> {
    if (bytes.size < 112) return emptySet()
    val buf = ByteBuffer.wrap(bytes).order(ByteOrder.LITTLE_ENDIAN)
    val (strCount, strOff, typeCount, typeOff) =
        intArrayOf(buf.getInt(56), buf.getInt(60), buf.getInt(64), buf.getInt(68))
    val (clsCount, clsOff) = buf.getInt(96) to buf.getInt(100)
    val names = HashSet<String>(clsCount)
    for (i in 0 until clsCount) {
        val typeIdx = buf.getInt(clsOff + i * 32)
        if (typeIdx !in 0 until typeCount) continue
        val strIdx = buf.getInt(typeOff + typeIdx * 4)
        if (strIdx !in 0 until strCount) continue
        var pos = buf.getInt(strOff + strIdx * 4)
        if (pos !in bytes.indices) continue
        while (pos < bytes.size && (bytes[pos].toInt() and 0x80) != 0) pos++
        if (++pos >= bytes.size) continue
        var end = pos
        while (end < bytes.size && bytes[end] != 0.toByte()) end++
        if (end - pos >= 2 && bytes[pos] == 'L'.code.toByte() && bytes[end - 1] == ';'.code.toByte()) {
            names.add(String(bytes, pos + 1, end - pos - 2, Charsets.UTF_8).replace('/', '.'))
        }
    }
    return names
}
