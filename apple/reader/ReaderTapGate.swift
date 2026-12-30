import WebKit

#if os(iOS)
  import UIKit
#else
  import AppKit
#endif

/// WebKit can report a script's click as a link activation. Only the next navigation
/// can use a tap. Allow half a second for WebKit to deliver it from the content process.
@MainActor final class ReaderTapGate: ReaderLinkGate {
  private var lastPress = -TimeInterval.infinity

  override var scriptedLinks: Bool { true }

  override func webView(_ webView: WKWebView, didCommit navigation: WKNavigation!) {
    super.webView(webView, didCommit: navigation)
    #if os(iOS)
      let tap = UITapGestureRecognizer(target: self, action: #selector(pressed))
      tap.cancelsTouchesInView = false
      tap.delaysTouchesEnded = false
    #else
      let tap = NSClickGestureRecognizer(target: self, action: #selector(pressed))
      tap.delaysPrimaryMouseButtonEvents = false
    #endif
    tap.delegate = self
    webView.addGestureRecognizer(tap)
  }

  @objc private func pressed() {
    lastPress = ProcessInfo.processInfo.systemUptime
  }

  override func takePress() -> Bool {
    defer { lastPress = -.infinity }
    return ProcessInfo.processInfo.systemUptime - lastPress < 0.5
  }
}

#if os(iOS)
  extension ReaderTapGate: UIGestureRecognizerDelegate {
    func gestureRecognizer(
      _ gestureRecognizer: UIGestureRecognizer,
      shouldRecognizeSimultaneouslyWith otherGestureRecognizer: UIGestureRecognizer
    ) -> Bool { true }
  }
#else
  extension ReaderTapGate: NSGestureRecognizerDelegate {
    func gestureRecognizer(
      _ gestureRecognizer: NSGestureRecognizer,
      shouldRecognizeSimultaneouslyWith otherGestureRecognizer: NSGestureRecognizer
    ) -> Bool { true }
  }
#endif
