package exact.android

internal data class FrameDocument(val source: String, private val flags: Int) {
    val scripts = flags and 1 != 0
    val listens = flags and 2 != 0
    val inline = source.startsWith("data:text/html", ignoreCase = true)
    val canLoad = inline || source.startsWith("https://", ignoreCase = true)
    private var pending = false
    var gone = false
        private set

    // Keep the doctype first so the browser retains the page's layout mode.
    fun inlineHtml(bytes: ByteArray): ByteArray {
        if (!scripts) return bytes
        val html = bytes.decodeToString()
        val end = Regex("""(?i)^\uFEFF?\s*<!doctype\s[^>]*>""").find(html)?.value?.length ?: 0
        return StringBuilder(html).insert(end, "<script>$LINK_POLICY</script>").toString().toByteArray()
    }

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
        fun link(scheme: String?) = scheme.equals("http", true) || scheme.equals("https", true)
    }
}

// WebView runs javascript: links locally, outside the navigation delegate.
internal const val BLOCKED = "Blocked iframe link scheme"
internal const val LINK_POLICY = """
    addEventListener("click", event => {
      if (event.composedPath().some(item => item.protocol === "javascript:")) {
        event.preventDefault();
        console.warn("$BLOCKED");
      }
    }, true)
"""
