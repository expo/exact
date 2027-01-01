package android.content

import android.content.pm.PackageManager

open class Context {
    val packageManager = PackageManager()
    val contentResolver = Any()
}

data class ComponentName(val name: String) {
    constructor(context: Context, name: String) : this(name)
}

class Intent(val action: String? = null) {
    companion object {
        const val ACTION_MAIN = "android.intent.action.MAIN"
        const val CATEGORY_LAUNCHER = "android.intent.category.LAUNCHER"
        const val CATEGORY_LEANBACK_LAUNCHER = "android.intent.category.LEANBACK_LAUNCHER"
        const val FLAG_ACTIVITY_NEW_TASK = 0x10000000
    }

    constructor(other: Intent) : this(other.action) {
        categories.addAll(other.categories)
        extras.putAll(other.extras)
        flags = other.flags
        target = other.target
        only = other.only
    }

    private val categories = mutableSetOf<String>()
    fun addCategory(name: String) = apply { categories.add(name) }
    fun hasCategory(name: String) = name in categories
    val extras = mutableMapOf<String, Any>()
    var flags = 0
    var target: String? = null
    var only: String? = null
    val data: Any? = null
    fun setPackage(name: String?) = apply { only = name }
    fun setClassName(context: Context, name: String) = apply { target = name }
    fun addFlags(more: Int) = apply { flags = flags or more }
    fun getBooleanExtra(name: String, fallback: Boolean) = extras[name] as? Boolean ?: fallback
    fun putExtra(name: String, value: Boolean) = apply { extras[name] = value }
}
