package android.content

class Context {
    val manager = android.view.accessibility.AccessibilityManager()
    fun <T> getSystemService(type: Class<T>): T? = type.cast(manager)
}
