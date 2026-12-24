package exact.android

internal data class FrameDocument(val source: String, private val flags: Int) {
    val scripts = flags and 1 != 0
    val listens = flags and 2 != 0
    val inline = source.startsWith("data:text/html", ignoreCase = true)
    val canLoad = inline || source.startsWith("https://", ignoreCase = true)
    private var pending = false
    var gone = false
        private set

    fun start() {
        pending = !gone
    }

    fun finish(): Boolean {
        if (!pending) return false
        pending = false
        return true
    }

    fun rendererGone(dispose: () -> Unit): Boolean {
        gone = true
        pending = false
        dispose()
        return true
    }

    companion object {
        fun link(scheme: String?) = scheme == "http" || scheme == "https"
    }
}
