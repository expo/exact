package org.json

/** The part of Android's classes that the providers use. Android's jar has no code to run here. */
class JSONObject(from: Map<*, *> = emptyMap<Any, Any>()) {
    companion object { @JvmField val NULL = Any() }

    private val members = LinkedHashMap<String, Any?>()

    init { for ((name, value) in from) members[name as String] = value }

    constructor(text: String) : this(Reader(text).members())

    fun put(name: String, value: Any?) = apply { if (value == null) members.remove(name) else members[name] = value }
    fun opt(name: String) = members[name]
    fun getString(name: String) = members.getValue(name).toString()
    fun getLong(name: String) = members.getValue(name) as Long
    fun optBoolean(name: String) = members[name] == true
    fun optJSONObject(name: String) = members[name] as? JSONObject
    fun optJSONArray(name: String) = members[name] as? JSONArray
    fun getJSONArray(name: String) = members.getValue(name) as JSONArray
    override fun toString() = members.entries.joinToString(",", "{", "}") { (name, value) -> "${quoted(name)}:${written(value)}" }
}

class JSONArray(from: List<Any?> = emptyList()) {
    private val items = from.toMutableList()
    fun put(value: Any?) = apply { items.add(value) }
    fun length() = items.size
    fun getJSONObject(index: Int) = items[index] as JSONObject
    override fun toString() = items.joinToString(",", "[", "]", transform = ::written)
}

class JSONException(message: String) : Exception(message)

private fun quoted(text: String) = "\"" + text.replace("\\", "\\\\").replace("\"", "\\\"").replace("\n", "\\n") + "\""
private fun written(value: Any?) = if (value is String) quoted(value) else if (value === JSONObject.NULL) "null" else value.toString()

private class Reader(private val text: String) {
    private var at = 0

    private fun next(): Char {
        while (text.getOrNull(at)?.isWhitespace() == true) at++
        return text.getOrNull(at) ?: throw JSONException("End of input")
    }

    private fun take(expected: Char) {
        if (next() != expected) throw JSONException("Expected $expected at $at")
        at++
    }

    private fun <T> list(open: Char, close: Char, item: () -> T): List<T> {
        take(open)
        val items = mutableListOf<T>()
        while (next() != close) {
            if (items.isNotEmpty()) take(',')
            items.add(item())
        }
        take(close)
        return items
    }

    fun members(): Map<String, Any?> = list('{', '}') { string().also { take(':') } to value() }.toMap()

    private fun string(): String {
        take('"')
        val made = StringBuilder()
        while (text[at] != '"') {
            if (text[at] == '\\') at++
            made.append(if (text[at] == 'n' && text[at - 1] == '\\') '\n' else text[at])
            at++
        }
        at++
        return made.toString()
    }

    private fun value(): Any? = when (next()) {
        '{' -> JSONObject(members())
        '[' -> JSONArray(list('[', ']', ::value))
        '"' -> string()
        else -> {
            val word = text.substring(at).takeWhile { it.isLetterOrDigit() || it in "-+." }
            at += word.length
            when (word) {
                "true", "false" -> word == "true"
                "null" -> JSONObject.NULL
                else -> word.toLongOrNull() ?: throw JSONException("Unexpected $word at $at")
            }
        }
    }
}
