package android.content

open class Context(val cacheDir: java.io.File) {
    val applicationContext get() = this
}
