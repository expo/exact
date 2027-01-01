import WebKit

/// An HTTPS declaration has its own ephemeral store and no document bridge.
@MainActor final class ReaderPageGate: ExactWebViewNavigationGate {
  private let scripts: Bool
  private let live: @MainActor () -> Bool
  private let loaded: @MainActor () -> Bool
  enum Post { case sent, busy, cancel }
  var ask: (@MainActor (UInt64, String) -> Post)?
  private var initial = true
  private var approved: URL?
  private var provisional = false
  private var committed = "about:blank"
  // The high bit distinguishes page decisions from dialog replies. A replacement
  // starts a new sequence even at the same scene node and generation.
  private var token = UInt64.random(in: (1 << 31)...UInt64(UInt32.max)) << 32
  private var pending: CheckedContinuation<Bool, Never>?

  init(
    scripts: Bool, live: @escaping @MainActor () -> Bool, loaded: @escaping @MainActor () -> Bool
  ) {
    self.scripts = scripts
    self.live = live
    self.loaded = loaded
    super.init(policy: ExactWebViewPolicy(allowedOrigins: []))
  }

  override var showsPage: Bool { true }

  override func pageView(_ source: String) -> WKWebView? {
    guard let url = URL(string: source.trimmingCharacters(in: .whitespacesAndNewlines)),
      ExactWebViewPolicy.origin(url, httpsOnly: false) != nil
    else { return nil }
    let view = ExactPageView(frame: .zero, configuration: webConfiguration(scripts: scripts))
    view.allowsLinkPreview = false
    view.navigationDelegate = self
    view.load(URLRequest(url: url))
    return view
  }

  func answer(_ request: UInt64, _ allow: Bool) {
    guard token == request, let reply = pending else { return }
    pending = nil
    reply.resume(returning: allow)
  }

  /// Ask until the engine takes the request. A full Mac worker queue refuses it for a moment.
  private func post(_ request: UInt64, _ value: String) {
    guard token == request, pending != nil else { return }
    guard !detached, live(), let ask else { return answer(request, false) }
    switch ask(request, value) {
    case .sent: return
    case .cancel: return answer(request, false)
    case .busy: break
    }
    Task { @MainActor [weak self] in
      try? await Task.sleep(nanoseconds: 1_000_000)
      self?.post(request, value)
    }
  }

  override func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
    let ended = terminated
    detach()
    ended?()
  }

  override func detach() {
    answer(token, false)
    ask = nil
    super.detach()
  }

  override func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction) async
    -> WKNavigationActionPolicy
  {
    guard !detached, live(), !action.shouldPerformDownload, let url = action.request.url
    else { return .cancel }
    let web = ExactWebViewPolicy.origin(url, httpsOnly: false) != nil
    if action.targetFrame?.isMainFrame == false {
      // A page writes these documents into its own frames.
      let written = ["about", "blob", "data"].contains(url.scheme?.lowercased())
      return web || written ? .allow : .cancel
    }
    guard web else { return .cancel }
    let next = approved
    approved = nil
    if initial || next == url && action.navigationType == .other {
      initial = false
      return .allow
    }
    // Same-document changes update the URL without a commit. During a redirect
    // WebKit already shows the destination, so keep the address we left.
    if !provisional, committed != "about:blank", let current = webView.url {
      committed = current.absoluteString
    }
    let kind: String
    // WebKit changes its provisional URL before asking about the redirected request.
    if provisional && webView.url == url {
      kind = "redirect"
    } else {
      switch action.navigationType {
      case .linkActivated: kind = "push"
      case .formSubmitted, .formResubmitted: kind = "form"
      default: kind = "automatic"
      }
    }
    answer(token, false)
    token += 1
    let request = token
    let value = "\(kind)\n\(committed)\n\(url.absoluteString)"
    let allow = await withCheckedContinuation { reply in
      pending = reply
      post(request, value)
    }
    guard allow, token == request, !detached, live() else { return .cancel }
    guard action.targetFrame == nil else { return .allow }
    // The frame has no second window. Open the page in its place, with the same request.
    approved = url
    webView.load(action.request)
    return .cancel
  }

  func webView(_ webView: WKWebView, decidePolicyFor response: WKNavigationResponse) async
    -> WKNavigationResponsePolicy
  {
    let disposition = (response.response as? HTTPURLResponse)?.value(
      forHTTPHeaderField: "Content-Disposition")?.prefix { $0 != ";" }
      .trimmingCharacters(in: CharacterSet(charactersIn: " \t\"")).lowercased()
    return !detached && live() && response.canShowMIMEType && disposition != "attachment"
      ? .allow : .cancel
  }

  func webView(_ webView: WKWebView, didStartProvisionalNavigation navigation: WKNavigation!) {
    provisional = true
  }

  func webView(
    _ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!,
    withError error: Error
  ) {
    provisional = false
  }

  override func webView(_ webView: WKWebView, didCommit navigation: WKNavigation!) {
    super.webView(webView, didCommit: navigation)
    provisional = false
    committed = webView.url?.absoluteString ?? "about:blank"
  }

  override func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
    // A full Mac worker queue can defer delivery beyond this delegate call.
    Task { @MainActor [weak self] in
      while let self, !self.detached, self.live(), !self.loaded() {
        do { try await Task.sleep(nanoseconds: 1_000_000) } catch { return }
      }
    }
  }
}
