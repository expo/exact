package exact.android

import android.content.Context
import dalvik.system.PathClassLoader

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
        val loader = ChildFirstDexLoader(edited, context.classLoader)
        return AppCodeNative.install(handle, null, loader, waker, nowMs)
    }
    return AppCodeNative.install(handle, edited, context.classLoader, waker, nowMs)
}

internal class ChildFirstDexLoader(
    dexPath: String,
    parent: ClassLoader,
) : PathClassLoader(dexPath, parent) {
    override fun loadClass(name: String, resolve: Boolean): Class<*> {
        findLoadedClass(name)?.let { return it }
        val loaded = try {
            findClass(name)
        } catch (_: ClassNotFoundException) {
            return super.loadClass(name, resolve)
        }
        if (resolve) resolveClass(loaded)
        return loaded
    }
}
