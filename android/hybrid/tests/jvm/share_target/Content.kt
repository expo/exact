package android.content

class ComponentName(val className: String)

class Intent(val action: String) {
    companion object {
        const val ACTION_MAIN = "android.intent.action.MAIN"
        const val ACTION_VIEW = "android.intent.action.VIEW"
        const val CATEGORY_LAUNCHER = "android.intent.category.LAUNCHER"
        const val EXTRA_SUBJECT = "android.intent.extra.SUBJECT"
        const val EXTRA_TEXT = "android.intent.extra.TEXT"
        const val EXTRA_TITLE = "android.intent.extra.TITLE"
        const val FLAG_ACTIVITY_NEW_TASK = 0x10000000
        const val FLAG_ACTIVITY_SINGLE_TOP = 0x20000000
        const val FLAG_ACTIVITY_CLEAR_TOP = 0x04000000
    }

    val extras = mutableMapOf<String, CharSequence>()
    val categories = mutableListOf<String>()
    var target = ""
    var flags = 0
    var data: android.net.Uri? = null

    fun getCharSequenceExtra(name: String): CharSequence? = extras[name]
    fun addCategory(name: String) = apply { categories += name }
    fun setClassName(from: android.app.Activity, name: String) = apply { target = name }
    fun addFlags(more: Int) = apply { flags = flags or more }
    fun setData(address: android.net.Uri) = apply { data = address }
}
