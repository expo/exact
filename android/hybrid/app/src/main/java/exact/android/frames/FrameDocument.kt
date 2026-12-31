package exact.android

import java.net.URLDecoder
import java.util.Base64

internal data class FrameDocument(
    val source: String,
    private val flags: Int,
    /** The name of the tab's own cookies and storage, or an empty string for the app's. */
    val partition: String = "",
    /** The origins whose pages can send a message, separated by spaces. */
    val origins: String = "",
    private val policy: Int = 0,
) {
    val opens get() = policy and 1 != 0
    val veto get() = policy and 2 != 0
    val scripts = flags and 1 != 0
    val fits = flags and 128 != 0
    val inline = source.startsWith("data:text/html", ignoreCase = true)
    val address = if (inline) source else source.trim { it <= ' ' }
    val canLoad = inline || address.startsWith("https://", ignoreCase = true)
    private var asked = false
    private var committed = false
    private var ended = false
    private var failure: String? = null
    private var failed = ""
    private var unreachable = false
    var loading = false
        private set
    /** The shown document has loaded, so its height is final until it changes itself. */
    var loaded = false
        private set
    var gone = false
        private set

    fun inlineHtml(nonce: String? = null): ByteArray {
        // A data URL preserves plus signs and percent signs outside an escape.
        val raw = source.substringAfter(',').replace("+", "%2B").replace(Regex("%(?![0-9a-fA-F]{2})"), "%25")
        val body = URLDecoder.decode(raw, "UTF-8")
        val bytes = if (source.substringBefore(',').endsWith(";base64", true)) {
            Base64.getDecoder().decode(body)
        } else body.toByteArray()
        if (!scripts && nonce == null) return bytes
        // Keep the doctype first so the browser retains the page's layout mode.
        val html = bytes.decodeToString()
        val end = Regex("""(?i)^\uFEFF?\s*<!doctype\s[^>]*>""").find(html)?.value?.length ?: 0
        val guard = if (scripts) "<script>$LINK_POLICY</script>" else ""
        val listener = nonce?.let { """<script nonce="$it">${formObserver(it, scripts)}</script>""" }.orEmpty()
        return StringBuilder(html).insert(end, listener + guard).toString().toByteArray()
    }

    fun listens(event: Int) = if (event == WINDOW) opens else flags and (2 shl event) != 0

    private fun settle() {
        asked = false
        loading = false
        ended = false
        failure = null
    }

    // A navigation leaves the shown document. Its unfinished load reports nothing more.
    fun ask() {
        settle()
        asked = !gone
    }

    fun start() {
        committed = false
        loaded = false
        loading = !gone
        if (failure == null) unreachable = false
    }

    fun fail(url: String, reason: String, answered: Boolean) {
        if (gone) return
        unreachable = !answered
        failed = url.substringBefore('#')
        failure = reason
    }

    // An HTTP error comes before its page starts, and a network error ends before its page is
    // shown. The failure is due once the page has both ended and been shown.
    private fun due() = failure.takeIf { ended && committed }?.also { settle() }

    fun commit(): String? {
        asked = false
        committed = true
        return due()
    }

    /** The outcome that is due: an error, or an empty string for a document that has loaded. */
    fun finish(url: String, shown: String?): String? {
        if (failure != null && url.substringBefore('#') == failed) {
            loading = false
            ended = true
            return due()
        }
        if (!loading || url != shown) return null
        settle()
        loaded = true
        return ""
    }

    fun stop(): Boolean {
        val stopped = loading || asked || failure != null
        settle()
        return stopped
    }

    // WebView titles an untitled page with its address, and its own error page with a message.
    fun title(title: String?, url: String): String {
        val bare = url.substringAfter("://").trimEnd('/')
        return if (title == null || unreachable || title.trimEnd('/') == bare) "" else title.replace('\n', ' ')
    }

    fun rendererGone(dispose: () -> Unit): Boolean {
        gone = true
        stop()
        dispose()
        return true
    }

    companion object {
        // The rows of FRAME_EVENTS.
        const val LOAD = 0
        const val NAVIGATE = 1
        const val CHANGED = 2
        const val SUCCEEDED = 3
        const val FAILED = 4
        // Not a row, but the number after them.
        const val WINDOW = 5
        // Sent as NAVIGATE with bit 3 set in the state.
        const val FORM = 6

        fun link(scheme: String?) = scheme.equals("http", true) || scheme.equals("https", true)
    }
}

// WebView runs javascript: links locally, outside the navigation delegate.
internal const val BLOCKED = "Blocked iframe link scheme"
internal const val LINK_POLICY = """
    addEventListener("click", event => {
      const script = item => item.protocol === "javascript:" ||
        (item instanceof SVGAElement && /^\s*javascript:/i.test(item.href.baseVal.replace(/[\t\n\r]/g, "")));
      if (event.composedPath().some(script)) {
        event.preventDefault();
        console.warn("$BLOCKED");
      }
    }, true)
"""

// Cancel before WebView can report a GET query as a link. Observe the event
// as it bubbles so a form handler can cancel it first. The content policy
// also covers submit(), which dispatches no event.
internal fun formObserver(nonce: String, scripts: Boolean) = """
(() => {
  document.currentScript?.remove()
  if (!$scripts) {
    if (window["$nonce"]) return
    window["$nonce"] = true
  }
  const report = console.info.bind(console)
  const now = performance.now.bind(performance)
  const read = Function.call.bind(Element.prototype.getAttribute)
  // A direct submission skips the event and can interrupt the initial load
  // even when the content policy blocks its request. Keep local dialogs.
  const submit = HTMLFormElement.prototype.submit
  HTMLFormElement.prototype.submit = function() {
    if (read(this, "method")?.toLowerCase() === "dialog") submit.call(this)
  }
  let until = 0
  if ($scripts) addEventListener("click", e => {
    if (e.isTrusted && e.detail > 0) until = now() + 500
  }, true)
  addEventListener("submit", e => {
    if (!e.isTrusted || e.defaultPrevented) return
    const attr = name => (e.submitter && read(e.submitter, "form" + name)) ?? read(e.target, name)
    if (attr("method")?.toLowerCase() === "dialog") return
    e.preventDefault()
    if ($scripts && now() >= until) return
    until = 0
    const target = attr("target") ?? document.querySelector("base[target]")?.target
    if (target && target.toLowerCase() !== "_self") return
    const action = attr("action")
    if (!action) return
    let address
    try { address = new URL(action, document.baseURI) } catch { return }
    if (address.protocol === "https:" || address.protocol === "http:") report("$nonce:" + address.href)
  })
})()
"""
