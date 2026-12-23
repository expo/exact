import WebKit

/// A passive document never waits for the app to decide whether it can leave.
@MainActor final class ReaderLinkGate: ExactWebViewNavigationGate {
  var report: ((UInt64, String) -> Bool)?
  private(set) var waiting: [String] = []
  private var retry: Task<Void, Never>?
  private var sent: UInt64 = 0

  override func webView(
    _ webView: WKWebView, decidePolicyFor action: WKNavigationAction
  ) async -> WKNavigationActionPolicy {
    guard action.navigationType == .linkActivated else {
      return await super.webView(webView, decidePolicyFor: action)
    }
    if !detached, action.sourceFrame.isMainFrame, action.targetFrame?.isMainFrame == true,
      webView.url?.absoluteString == "about:blank", let url = action.request.url,
      let scheme = url.scheme?.lowercased(), scheme == "http" || scheme == "https",
      let host = url.host, !host.isEmpty, waiting.count < 64
    {
      enqueue(url.absoluteString)
    }
    return .cancel
  }

  override func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
    detach()
  }

  override func detach() {
    super.detach()
    retry?.cancel()
    retry = nil
    waiting.removeAll()
    report = nil
  }

  // Retry a full worker queue in order. A replacement has its own gate.
  private func enqueue(_ destination: String) {
    guard let report else { return }
    waiting.append(destination)
    guard waiting.count == 1 else { return }
    retry = Task { @MainActor [weak self] in
      while let self, let next = self.waiting.first {
        if report(self.sent + 1, next) {
          // Applying the action can replace this document synchronously.
          guard !self.detached else { return }
          self.sent += 1
          self.waiting.removeFirst()
        } else {
          do { try await Task.sleep(nanoseconds: 1_000_000) } catch { return }
        }
      }
    }
  }
}
