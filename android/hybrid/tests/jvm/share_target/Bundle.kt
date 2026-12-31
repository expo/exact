package android.os

class Bundle(private val values: Map<String, String>) {
    fun getString(name: String) = values[name]
}
