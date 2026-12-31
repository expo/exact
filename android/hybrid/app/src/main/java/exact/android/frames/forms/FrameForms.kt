package exact.android

import android.net.Uri
import android.webkit.*
import java.util.UUID

internal const val FRAME_FORMS = true

internal open class FrameChrome : WebChromeClient() {
    // A 204 response ends a load without committing a document.
    override fun onProgressChanged(view: WebView, progress: Int) {
        if (progress == 100) (view.webViewClient as? FrameClient)?.settled(view)
    }
}

internal open class FrameClient(
    page: FrameDocument,
    dispose: () -> Unit,
    send: (Int, String, String, String) -> Unit,
) : PageClient(page, dispose, send) {
    private val nonce = if (page.inline && page.partition.isEmpty() && page.listens(FrameDocument.NAVIGATE)) {
        UUID.randomUUID().toString()
    } else null
    val forms get() = nonce != null

    fun console(view: WebView, message: String) {
        if (nonce == null || !message.startsWith("$nonce:") || view.url?.startsWith(url) != true) return
        val address = message.substringAfter(':')
        if (address.startsWith(url) || '\n' in address) return
        val parsed = Uri.parse(address)
        if (FrameDocument.link(parsed.scheme) && !parsed.host.isNullOrEmpty()) {
            send(FrameDocument.FORM, "", "", address)
        }
    }

    // A history traversal can stop before the next document commits. Never
    // enable scripts on the strength of a pending history entry.
    fun leaving(view: WebView) {
        if (forms && !page.scripts && !page.veto) view.settings.javaScriptEnabled = false
    }

    fun settled(view: WebView) {
        if (nonce == null || page.scripts || page.veto) return
        val inline = view.url?.substringBefore('#') == url
        if (view.settings.javaScriptEnabled == inline) return
        view.settings.javaScriptEnabled = inline
        // Back may have parsed the message while scripts were disabled.
        if (inline) view.evaluateJavascript(formObserver(nonce, false), null)
    }

    override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
        if (super.shouldOverrideUrlLoading(view, request)) return true
        if (request.isForMainFrame && request.url.toString().substringBefore('#') != url) leaving(view)
        return false
    }

    override fun doUpdateVisitedHistory(view: WebView, url: String, isReload: Boolean) {
        settled(view)
        super.doUpdateVisitedHistory(view, url, isReload)
    }

    override fun onPageFinished(view: WebView, url: String) {
        // A fast 204 can finish before WebView delivers its first progress notification.
        if (forms && view.progress == 100) settled(view)
        super.onPageFinished(view, url)
    }

    override fun document(): WebResourceResponse {
        if (nonce == null) return super.document()
        val html = page.inlineHtml().decodeToString()
        val parseOffline = !page.scripts && Regex("<(?:noscript|i?frame)", RegexOption.IGNORE_CASE).containsMatchIn(html)
        // WebView skips shouldOverrideUrlLoading for POST.
        val policy = buildString {
            append("form-action 'none'")
            if (!page.scripts) {
                append("; script-src 'nonce-$nonce'; object-src 'none'")
                if (page.veto || !parseOffline) append("; frame-src 'none'")
                if (page.veto) append("; sandbox allow-popups allow-forms allow-scripts")
            }
        }
        val script = """<script nonce="$nonce">${formObserver(nonce, page.scripts)}</script>"""
        val end = page.doctypeEnd(html)
        val body = if (parseOffline) {
            // Let the browser parse fallbacks and sandbox children before mounting them.
            val text = html.replace("&", "&amp;").replace("<", "&lt;")
            """${html.take(end)}<textarea hidden id="$nonce">$text</textarea>$script"""
        } else StringBuilder(html).insert(end, script).toString()
        val headers = mapOf("Content-Security-Policy" to policy)
        return WebResourceResponse("text/html", "UTF-8", 200, "OK", headers, body.byteInputStream())
    }
}

private fun formObserver(nonce: String, scripts: Boolean) = """
(() => {
  document.currentScript?.remove()
  if (!$scripts) {
    if (window["observer-$nonce"]) return
    window["observer-$nonce"] = true
    const show = () => {
      const source = document.getElementById("$nonce")
      if (!source) return
      const page = new DOMParser().parseFromString(source.value, "text/html")
      for (const fallback of page.querySelectorAll("noscript")) fallback.replaceWith(...fallback.childNodes)
      for (const frame of page.querySelectorAll("iframe")) {
        if (!frame.hasAttribute("sandbox")) frame.sandbox = "allow-forms allow-same-origin allow-top-navigation"
        frame.sandbox.value = frame.sandbox.value.toLowerCase()
        frame.sandbox.remove("allow-scripts")
      }
      for (const frame of page.querySelectorAll("frame")) frame.remove()
      document.replaceChild(page.documentElement, document.documentElement)
    }
    if (document.readyState === "loading") addEventListener("DOMContentLoaded", show)
    else show()
  }
  const report = console.info.bind(console)
  const now = performance.now.bind(performance)
  const listen = Function.call.bind(EventTarget.prototype.addEventListener)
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
  // WebView can report a GET with its field values before checking form-action.
  // Cancel synchronously where propagation stops, or at the end of bubbling.
  const finish = e => {
    if (!e.isTrusted || e.defaultPrevented || (!e.cancelBubble && e.currentTarget !== window)) return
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
  }
  addEventListener("submit", e => {
    if (e.isTrusted) for (const node of e.composedPath()) listen(node, "submit", finish)
  }, true)
})()
"""
