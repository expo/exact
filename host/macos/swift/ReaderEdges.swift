import AppKit
import WebKit

/// A reader that controls of the app cover at its edges (`scroll-padding`, LLP 1253.002 D6).
@MainActor
final class EdgeReader: EdgeReaderBase {
  /// The covered part from each edge of the frame, in points. It includes the safe area there.
  var covered = NSEdgeInsets() {
    didSet { if !NSEdgeInsetsEqual(covered, oldValue) { needsLayout = true } }
  }

  /// `ExactWebViewReader` gives these edges to WebKit.
  override var safeAreaInsets: NSEdgeInsets {
    let safe = super.safeAreaInsets
    return NSEdgeInsets(
      top: max(safe.top, covered.top), left: max(safe.left, covered.left),
      bottom: max(safe.bottom, covered.bottom), right: max(safe.right, covered.right))
  }

  override func layout() {
    super.layout()
    if #unavailable(macOS 26.0) { pad() }
  }

  override func didAddSubview(_ subview: NSView) {
    super.didAddSubview(subview)
    needsLayout = true
  }

  private weak var padded: WKWebView?
  private var padding = NSEdgeInsets()
  private var waiting: Task<Void, Never>?

  /// WebKit before macOS 26 takes no covered edges, so the document gets the room as padding.
  private func pad() {
    guard let content, content !== padded || !NSEdgeInsetsEqual(covered, padding) else { return }
    (padded, padding) = (content, covered)
    let edges = [covered.top, covered.right, covered.bottom, covered.left]
    waiting?.cancel()
    waiting = Task { [weak content] in
      while content?.isLoading == true {
        do { try await Task.sleep(nanoseconds: 20_000_000) } catch { return }
      }
      guard !Task.isCancelled, let content else { return }
      content.callAsyncJavaScript(
        """
        document.getElementById("exact-edges")?.remove();
        const own = getComputedStyle(document.documentElement);
        const style = document.createElement("style");
        style.id = "exact-edges";
        style.textContent = "html{" + ["top", "right", "bottom", "left"].map((side, i) =>
          `padding-${side}:${parseFloat(own.getPropertyValue("padding-" + side)) + edges[i]}px`
          + `!important;scroll-padding-${side}:${edges[i]}px`).join(";") + "}";
        document.documentElement.append(style);
        """, arguments: ["edges": edges], in: nil, in: .world(name: "exact.webview.edges"))
    }
  }
}
