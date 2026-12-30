package android.content

class ComponentName(val className: String)

class Intent(name: String, private var fields: Array<String>?, val flags: Int = 0) {
    companion object {
        const val FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY = 0x100000
    }

    val component: ComponentName? = ComponentName(name)
    fun getStringArrayExtra(key: String) = fields.takeIf { key == "reminder" }
    fun removeExtra(key: String) {
        check(key == "reminder")
        fields = null
    }
}
