package android.util

data class Range<T : Comparable<T>>(val lower: T, val upper: T)

data class Size(val width: Int, val height: Int)

object Log {
    fun w(tag: String, message: String) = 0
    fun e(tag: String, message: String, error: Throwable) = 0
}
