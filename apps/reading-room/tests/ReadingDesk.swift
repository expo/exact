import AppKit
import ExactAppModules
import ExactWebview
import LocalReadingDesk
import WebKit

@main struct ReadingDeskTest {
  @MainActor static func main() async throws {
    _ = NSApplication.shared
    let base = CommandLine.arguments[1]
    var reports = [String]()
    let events = ExactNativeEvents(
      emit: { _, text in
        let event = try! JSONSerialization.jsonObject(with: Data(text.utf8)) as! [String: Any]
        precondition(event["exact:event"] as? String == "onstatus")
        reports.append((event["args"] as! [String])[0])
      }, onIntrinsicSize: { _ in })
    let provider = LocalReadingDeskProvider()
    let module = provider.init(context: ExactModuleContext())
    let pane = try provider.views["article-pane"]!.create(
      module: module, props: ["src": base + "/first"], events: events)
    let window = NSWindow(
      contentRect: NSRect(x: 0, y: 0, width: 480, height: 320), styleMask: .borderless,
      backing: .buffered, defer: false)
    let root = pane.view
    root.frame = window.contentView!.bounds
    window.contentView!.addSubview(root)
    let page = root.subviews.compactMap { $0 as? WKWebView }.first!
    func wait(_ label: String, _ condition: () -> Bool) async throws {
      let deadline = Date().addingTimeInterval(10)
      while !condition() {
        precondition(Date() < deadline, "Timed out waiting for \(label): \(reports)")
        try await Task.sleep(for: .milliseconds(25))
      }
    }
    try await wait("first") { reports.contains("/first") && !page.isLoading }
    precondition(!page.configuration.websiteDataStore.isPersistent && !page.isInspectable)
    try pane.command("toggle", args: [:])
    precondition(page.isHidden)
    try pane.setProps(["src": base + "/second"])
    try await wait("hidden page") { reports.contains("/second") && !page.isLoading }
    try pane.command("toggle", args: [:])
    try pane.command("focus", args: [:])
    let back = NSEvent.keyEvent(
      with: .keyDown, location: .zero, modifierFlags: [.command], timestamp: 0,
      windowNumber: window.windowNumber, context: nil, characters: "[",
      charactersIgnoringModifiers: "[", isARepeat: false, keyCode: 33)!
    precondition(root.performKeyEquivalent(with: back))
    try await wait("shortcut") { page.title == "/first" && page.canGoForward && !page.isLoading }
    try pane.command("capture", args: [:])
    try await wait("snapshot") { root.subviews.contains { ($0 as? NSImageView)?.image != nil } }
    precondition(page.isHidden)
    try pane.command("capture", args: [:])
    precondition(!page.isHidden)
    try pane.command("float", args: [:])
    precondition(page.window is NSPanel)
    try pane.command("float", args: [:])
    precondition(page.window === window && page.canGoForward)
    try pane.command("inspect", args: [:])
    precondition(page.isInspectable)
    try pane.command("inspect", args: [:])
    precondition(!page.isInspectable)
    _ = try await page.evaluateJavaScript(
      """
      const link = document.createElement("a")
      link.href = "/download"
      link.download = "article.txt"
      link.click()
      """)
    try await wait("download with no active window") { reports.contains("Download declined") }
    precondition(window.attachedSheet == nil && page.url?.path == "/first")
    try pane.command("float", args: [:])
    pane.destroy()
    precondition(page.window == nil && page.navigationDelegate == nil && page.uiDelegate == nil)
    module.destroy()

    let sink = Receipt()
    let browser = try makeBrowser(
      src: base + "/first", events: ExactNativeEvents(emit: { _, _ in }, onIntrinsicSize: { _ in }),
      downloads: sink)
    try await wait("receipt page") { browser.page.title == "/first" && !browser.page.isLoading }
    try browser.instance.setProps(["src": base + "/receipt"])
    try await wait("attachment") { sink.finished }
    let bytes = try Data(contentsOf: sink.destination)
    precondition(bytes == Data("receipt".utf8))
    browser.instance.destroy()
  }
}

@MainActor private final class Receipt: NSObject, WKDownloadDelegate {
  let destination = URL(fileURLWithPath: CommandLine.arguments[0])
    .deletingLastPathComponent().appendingPathComponent(UUID().uuidString)
  var finished = false
  func download(
    _ download: WKDownload, decideDestinationUsing response: URLResponse,
    suggestedFilename: String
  ) async -> URL? {
    precondition(response.url?.host == "127.0.0.1" && response.url?.path == "/receipt")
    return destination
  }

  func downloadDidFinish(_ download: WKDownload) { finished = true }
}
