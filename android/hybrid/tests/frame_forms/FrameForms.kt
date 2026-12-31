// Build with FrameClient.kt, FrameDocument.kt and forms/FrameForms.kt, then run
// adb shell am instrument -w org.exact.frameforms/exact.android.FrameForms
package exact.android

import android.app.Activity
import android.app.Instrumentation
import android.content.Intent
import android.os.Bundle
import android.os.SystemClock
import android.view.KeyEvent
import android.view.MotionEvent
import android.webkit.*
import java.net.ServerSocket
import java.net.SocketTimeoutException
import java.util.concurrent.CountDownLatch
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit.SECONDS

class FormPage : Activity()

class FrameForms : Instrumentation() {
    override fun onCreate(arguments: Bundle?) = start()

    override fun onStart() {
        val intent = Intent(targetContext, FormPage::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        val activity = startActivitySync(intent)
        ServerSocket(0).use { server ->
            val save = "http://127.0.0.1:${server.localPort}/save"
            checkPage(activity, save, scripts = false, veto = false)
            checkPage(activity, save, scripts = false, veto = true)
            checkPage(activity, save, scripts = true, veto = false)
            server.soTimeout = 500
            try {
                server.accept().use { error("The form contacted the server") }
            } catch (_: SocketTimeoutException) {
                finish(Activity.RESULT_OK, Bundle().apply { putString("result", "3 documents, no requests") })
            }
        }
    }

    private fun checkPage(activity: Activity, save: String, scripts: Boolean, veto: Boolean) {
        val send = "https://example.com/send"
        val html = """
            <meta name="viewport" content="width=device-width">
            <style>body{margin:0}button{display:block;width:160px;height:48px}</style>
            <body>
            ${if (scripts) "" else "<noscript>"}
            <form action="$send">
              <button>Send</button>
              <button formmethod="post" formaction="$save">Save</button>
              <button formtarget="_blank">Blank</button>
              <button id="cancel">Cancel</button>
              <button type="button" onclick="twice()">Twice</button>
              <button type="button" onclick="later()">Later</button>
              <input name="reply" value="private">
            </form>
            ${if (scripts) "" else "</noscript>"}
            ${if (scripts) "" else "<iframe src='https://example.org/child'></iframe>"}
            <script>
              document.title = "ran"
              const form = document.forms[0]
              form.onsubmit = e => {
                if (e.submitter?.id === "cancel") e.preventDefault()
                e.stopPropagation()
              }
              function twice() {
                form.requestSubmit()
                form.requestSubmit()
              }
              function later() {
                setTimeout(() => { form.requestSubmit(); console.info("expired") }, 600)
              }
              console.info("other:$send")
              form.submit()
              form.requestSubmit()
              history.replaceState(null, "", "?step=2")
            </script>
        """
        val page = FrameDocument("data:text/html,$html", if (scripts) 7 else 6, policy = if (veto) 2 else 0)
        val events = LinkedBlockingQueue<Pair<Int, String>>()
        val child = CountDownLatch(1)
        val client = object : FrameClient(page, { error("Renderer exited") }, { kind, _, _, destination ->
            if (kind == FrameDocument.FORM || page.listens(kind)) events.add(kind to destination)
        }) {
            override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? {
                if (request.url.toString() != "https://example.org/child") return super.shouldInterceptRequest(view, request)
                child.countDown()
                val body = "<script>console.info('child ran')</script>"
                return WebResourceResponse("text/html", "UTF-8", body.byteInputStream())
            }
        }
        val expired = CountDownLatch(1)
        lateinit var web: WebView
        runOnMainSync {
            web = WebView(activity)
            activity.setContentView(web)
            web.requestFocus()
            web.settings.javaScriptEnabled = page.scripts || client.forms
            web.settings.setSupportMultipleWindows(!veto)
            web.webViewClient = client
            web.webChromeClient = object : FrameChrome() {
                override fun onConsoleMessage(message: ConsoleMessage): Boolean {
                    check(message.message() != "child ran")
                    if (message.message() == "expired") expired.countDown()
                    client.console(web, message.message())
                    return true
                }
            }
            web.loadUrl(client.url)
        }
        fun expect(kind: Int, destination: String) {
            val event = events.poll(30, SECONDS)
            check(event == kind to destination) { "Expected $kind $destination, got $event" }
        }
        val pos = IntArray(2)
        fun loaded() {
            expect(FrameDocument.LOAD, "")
            val ready = CountDownLatch(1)
            runOnMainSync {
                web.postVisualStateCallback(1, object : WebView.VisualStateCallback() {
                    override fun onComplete(id: Long) {
                        web.getLocationOnScreen(pos)
                        ready.countDown()
                    }
                })
            }
            check(ready.await(30, SECONDS))
        }
        loaded()
        check((child.count == 0L) == (!scripts && !veto))
        fun tap(row: Int) {
            val density = activity.resources.displayMetrics.density
            val x = pos[0] + 80 * density
            val y = pos[1] + (24 + row * 48) * density
            val time = SystemClock.uptimeMillis()
            for (action in listOf(MotionEvent.ACTION_DOWN, MotionEvent.ACTION_UP)) {
                val event = MotionEvent.obtain(time, SystemClock.uptimeMillis(), action, x, y, 0)
                sendPointerSync(event)
                event.recycle()
            }
        }
        for (selector in listOf("input", "button")) {
            val focused = CountDownLatch(1)
            runOnMainSync {
                web.evaluateJavascript("document.querySelector('$selector').focus()") { focused.countDown() }
            }
            check(focused.await(30, SECONDS))
            sendKeyDownUpSync(KeyEvent.KEYCODE_ENTER)
            if (!scripts) expect(FrameDocument.FORM, send)
        }
        // A scripted page needs a pointer press. Return alone must leave Save first.
        tap(1)
        expect(FrameDocument.FORM, save)
        tap(0)
        expect(FrameDocument.FORM, send)
        tap(2)
        if (scripts) {
            tap(3)
            tap(5)
            check(expired.await(30, SECONDS))
            tap(1)
            expect(FrameDocument.FORM, save)
            tap(4)
            expect(FrameDocument.FORM, send)
        }
        // A second destination makes a duplicate or an intervening report visible.
        tap(1)
        expect(FrameDocument.FORM, save)
        if (!scripts && !veto) {
            // A reload can parse the document while the observer is off.
            runOnMainSync {
                client.leaving(web)
                web.reload()
            }
            loaded()
            tap(0)
            expect(FrameDocument.FORM, send)
        }
        runOnMainSync {
            check(web.url == client.url + (if (scripts) "?step=2" else "") && (web.title == "ran") == scripts)
            activity.setContentView(android.view.View(activity))
            web.destroy()
        }
    }
}
