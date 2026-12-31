package exact.android

import android.graphics.Bitmap
import android.net.Uri
import android.util.Log
import android.webkit.*
import java.util.UUID

private const val TAG = "ExactFrame"

internal class FrameClient(
    private val page: FrameDocument,
    private val dispose: () -> Unit,
    private val send: (Int, String, String, String) -> Unit,
) : WebViewClient() {
    val url = if (page.inline) "https://${UUID.randomUUID()}.exact.invalid/" else page.address

    private val nonce = if (page.inline && page.partition.isEmpty() && page.listens(FrameDocument.NAVIGATE)) {
        UUID.randomUUID().toString()
    } else null
    val forms get() = nonce != null

    fun console(view: WebView, message: String) {
        if (nonce == null || !message.startsWith("$nonce:") || view.url?.substringBefore('#') != url) return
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

    override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? {
        if (!page.inline || !request.isForMainFrame || request.url.toString() != url) return null
        return try {
            // WebView skips shouldOverrideUrlLoading for POST. Stop forms before submission.
            val headers = if (nonce == null) emptyMap() else {
                val policy = buildString {
                    append("form-action 'none'")
                    if (!page.scripts) {
                        append("; script-src 'nonce-$nonce'; frame-src 'none'; object-src 'none'")
                        if (page.veto) append("; sandbox allow-popups allow-forms allow-scripts")
                    }
                }
                mapOf("Content-Security-Policy" to policy)
            }
            WebResourceResponse("text/html", "UTF-8", 200, "OK", headers, page.inlineHtml(nonce).inputStream())
        } catch (_: IllegalArgumentException) {
            WebResourceResponse("text/html", "UTF-8", 400, "Bad data", emptyMap(), null)
        }
    }

    override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
        if (FrameDocument.link(request.url.scheme)) {
            if (!request.isForMainFrame) return false
            val destination = request.url.toString()
            if (page.veto && destination.startsWith(url)) return !destination.startsWith("$url#")
            if (request.hasGesture() && !request.isRedirect) {
                send(FrameDocument.NAVIGATE, "", "", destination)
            }
            if (page.veto) return true
            if (destination.substringBefore('#') != url) leaving(view)
            page.ask()
            return false
        }
        Log.w(TAG, BLOCKED)
        return true
    }

    override fun onPageStarted(view: WebView, url: String, icon: Bitmap?) = page.start()

    override fun doUpdateVisitedHistory(view: WebView, url: String, isReload: Boolean) {
        settled(view)
        val failure = page.commit()
        send(FrameDocument.CHANGED, "", "", "")
        if (failure != null) failed(failure)
    }

    override fun onPageCommitVisible(view: WebView, url: String) {
        if (page.scripts && page.partition.isEmpty() && (!page.inline || url != this.url)) view.evaluateJavascript(LINK_POLICY, null)
    }

    override fun onPageFinished(view: WebView, url: String) {
        val failure = page.finish(url, view.url) ?: return
        if (failure.isNotEmpty()) return failed(failure)
        // The document can have reached its height before it loaded.
        if (page.fits) view.requestLayout()
        send(FrameDocument.LOAD, "", "", "")
        send(FrameDocument.SUCCEEDED, "", "", "")
    }

    private fun failed(reason: String) {
        Log.w(TAG, "iframe load failed ($reason)")
        send(FrameDocument.FAILED, "NetworkError", reason, "")
    }

    private fun failed(request: WebResourceRequest, reason: String, answered: Boolean) {
        if (request.isForMainFrame) page.fail(request.url.toString(), reason, answered)
    }

    override fun onReceivedError(view: WebView, request: WebResourceRequest, error: WebResourceError) =
        failed(request, error.description.toString(), answered = false)

    override fun onReceivedHttpError(view: WebView, request: WebResourceRequest, response: WebResourceResponse) =
        failed(request, "HTTP ${response.statusCode}", answered = true)

    override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
        Log.w(TAG, "iframe renderer exited")
        page.stop()
        send(FrameDocument.FAILED, "crashed", "the page's renderer ended", "")
        return page.rendererGone(dispose)
    }
}
