package android.util

object Log {
    val lines = ArrayList<String>()

    @JvmStatic fun w(tag: String, text: String): Int = lines.add("$tag: $text").let { 0 }

    @JvmStatic fun e(tag: String, text: String): Int = w(tag, text)
}
