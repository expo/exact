import Foundation
import WebKit

/// A local document never waits for the app to decide whether it can leave.
@MainActor class ReaderLinkGate: ExactWebViewNavigationGate, WKScriptMessageHandler {
  var reportsAll = false
  var report: ((UInt64, String) -> Bool)?
  private(set) var waiting: [String] = []
  private(set) var retry: Task<Void, Never>?
  private var sent: UInt64 = 0

  private weak var forms: WKUserContentController?
  private let world = WKContentWorld.world(name: "exact.reader.forms")

  func takePress() -> Bool { true }

  // Read the action before WebKit builds a GET query or a POST body. Keep the
  // handler in a separate world so the document cannot call it directly.
  override func observeForms(in view: WKWebView) {
    let controller = view.configuration.userContentController
    forms = controller
    controller.add(self, contentWorld: world, name: "submission")
    controller.addUserScript(
      WKUserScript(
        source: """
          addEventListener("submit", event => {
            if (!event.isTrusted || event.defaultPrevented) return
            const form = event.target, button = event.submitter
            const read = (element, name) => Element.prototype.getAttribute.call(element, name)
            const attr = name => (button && read(button, "form" + name)) ?? read(form, name)
            const target = attr("target") ?? document.querySelector("base[target]")?.target
            const action = attr("action")
            const same = !target || target.toLowerCase() === "_self"
            const navigates = same && attr("method")?.toLowerCase() !== "dialog"
            let address = ""
            if (navigates && action) {
              try { address = new URL(action, document.baseURI).href } catch {}
            }
            window.webkit.messageHandlers.submission.postMessage(address)
          })
          """, injectionTime: .atDocumentEnd, forMainFrameOnly: true, in: world))
  }

  func userContentController(
    _ controller: WKUserContentController, didReceive message: WKScriptMessage
  ) {
    guard !detached, message.frameInfo.isMainFrame, takePress(),
      let action = message.body as? String, let url = URL(string: action),
      eligible(url)
    else { return }
    enqueue("form\n" + url.absoluteString)
  }

  private func eligible(_ url: URL) -> Bool {
    guard let scheme = url.scheme?.lowercased(), scheme == "http" || scheme == "https",
      let host = url.host, !host.isEmpty
    else { return false }
    return waiting.count < 64
  }

  override func decision(
    _ url: URL?, _ type: WKNavigationType, fromMain: Bool, toMain: Bool?, current: URL?
  ) async -> WKNavigationActionPolicy {
    let pressed = takePress()
    let policy = await super.decision(
      url, type, fromMain: fromMain, toMain: toMain, current: current)
    guard policy == .cancel, !detached, fromMain, toMain == true,
      fragment(current) != nil, let url, eligible(url)
    else { return policy }
    // A passive document has no tap observer. Only a link activation implies a press.
    if pressed && (type == .linkActivated || (reportsAll && scriptedLinks && type == .other)) {
      enqueue(url.absoluteString)
    } else if reportsAll && (type == .other || type == .linkActivated) {
      enqueue("automatic\n" + url.absoluteString)
    }
    return policy
  }

  override func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
    let ended = terminated
    detach()
    ended?()
  }

  override func detach() {
    forms?.removeScriptMessageHandler(forName: "submission", contentWorld: world)
    forms = nil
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
        let accepted = report(self.sent + 1, next)
        // Applying the action can replace this document synchronously.
        guard !self.detached else { return }
        if accepted {
          self.sent += 1
          self.waiting.removeFirst()
        } else {
          do { try await Task.sleep(nanoseconds: 1_000_000) } catch { return }
        }
      }
      self?.retry = nil
    }
  }
}
