@file:Suppress("UNUSED_PARAMETER")

package exact.android

import android.webkit.WebChromeClient
import android.webkit.WebView

internal const val FRAME_FORMS = false
internal typealias FrameClient = PageClient
internal typealias FrameChrome = WebChromeClient
internal val FrameClient.forms get() = false
internal fun FrameClient.console(view: WebView, message: String) = Unit
internal fun FrameClient.leaving(view: WebView) = Unit
internal fun FrameClient.settled(view: WebView) = Unit
