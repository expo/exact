package android.content

import android.appwidget.AppWidgetManager

open class Context {
    val home = AppWidgetManager()
    fun <T> getSystemService(type: Class<T>): T? = type.cast(home)
}

data class ComponentName(val context: Context, val name: String)

class Intent(val action: String) {
    var component: ComponentName? = null
    val extras = mutableMapOf<String, String>()
    fun setComponent(name: ComponentName) = apply { component = name }
    fun putExtra(name: String, value: String) = apply { extras[name] = value }
}
