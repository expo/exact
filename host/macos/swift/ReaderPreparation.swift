import WebKit

/// One empty page per opted-in session. A view that has seen a document never returns.
@MainActor
final class ExactWebViewPreparation: NSObject, WKNavigationDelegate {
  private let scripts: Bool
  private let rules: String
  private var pending: Task<Void, Never>?
  private var warming: WKWebView?
  private(set) var ready: WKWebView?
  private var closed = false

  init(scripts: Bool, rules: String) {
    self.scripts = scripts
    self.rules = rules
  }

  func start() {
    guard !closed, pending == nil, warming == nil, ready == nil else { return }
    pending = Task { @MainActor [weak self, scripts, rules] in
      defer { self?.pending = nil }
      do {
        // Keep WebKit initialization off the first frame and the opening interaction.
        try await Task.sleep(nanoseconds: 250_000_000)
        guard self != nil, let view = try await localReaderView(scripts: scripts, rules: rules),
          let self, !self.closed
        else { return }
        self.warming = view
        view.navigationDelegate = self
        view.frame = CGRect(x: 0, y: 0, width: 640, height: 100)
        view.loadHTMLString("<!doctype html><body></body>", baseURL: nil)
      } catch {
        // A demand load still has its own checked path.
      }
    }
  }

  func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
    guard warming === webView else { return }
    warming = nil
    ready = webView
  }

  func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
    if warming === webView { warming = nil }
  }

  func webView(
    _ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!,
    withError error: Error
  ) {
    if warming === webView { warming = nil }
  }

  func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
    if warming === webView { warming = nil }
    if ready === webView { ready = nil }
  }

  func take(scripts: Bool, rules: String) -> WKWebView? {
    guard self.scripts == scripts, self.rules == rules else { return nil }
    let view = ready
    ready = nil
    view?.navigationDelegate = nil
    start()
    return view
  }

  func close() {
    closed = true
    pending?.cancel()
    warming?.stopLoading()
    warming = nil
    ready = nil
  }
}
