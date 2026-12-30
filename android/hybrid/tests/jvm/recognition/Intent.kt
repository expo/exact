package android.content

class Intent(val action: String) {
    val extras = mutableMapOf<String, Any>()
    fun putExtra(name: String, value: Any) = apply { extras[name] = value }
}
