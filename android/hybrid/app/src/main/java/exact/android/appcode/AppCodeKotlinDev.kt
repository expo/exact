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
    val stringIdsSize = buf.getInt(56)
    val stringIdsOff = buf.getInt(60)
    val typeIdsSize = buf.getInt(64)
    val typeIdsOff = buf.getInt(68)
    val classDefsSize = buf.getInt(96)
    val classDefsOff = buf.getInt(100)
    val names = HashSet<String>(classDefsSize)
    for (i in 0 until classDefsSize) {
        val typeIdx = buf.getInt(classDefsOff + i * 32)
        if (typeIdx < 0 || typeIdx >= typeIdsSize) continue
        val strIdx = buf.getInt(typeIdsOff + typeIdx * 4)
        if (strIdx < 0 || strIdx >= stringIdsSize) continue
        val strDataOff = buf.getInt(stringIdsOff + strIdx * 4)
        val desc = readMutf8(bytes, strDataOff) ?: continue
        if (desc.startsWith("L") && desc.endsWith(";")) {
            names.add(desc.substring(1, desc.length - 1).replace('/', '.'))
        }
    }
    return names
}

private fun readMutf8(bytes: ByteArray, offset: Int): String? {
    var pos = offset
    if (pos < 0 || pos >= bytes.size) return null
    while (pos < bytes.size && (bytes[pos].toInt() and 0x80) != 0) pos++
    pos++
    if (pos >= bytes.size) return null
    var end = pos
    while (end < bytes.size && bytes[end] != 0.toByte()) end++
    return String(bytes, pos, end - pos, Charsets.UTF_8)
}
