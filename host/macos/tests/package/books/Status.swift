extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try! FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: root) }
    let first = root.appendingPathComponent("one.epub")
    let second = root.appendingPathComponent("two.epub")
    try! Data("one".utf8).write(to: first)
    try! Data("two".utf8).write(to: second)
    let link = root.appendingPathComponent("link.epub")
    try! FileManager.default.createSymbolicLink(at: link, withDestinationURL: second)
    let urls = CommandLine.arguments.contains("--pair") ? [first, link] : [first]
    applicationWillFinishLaunching(
      Notification(name: NSApplication.willFinishLaunchingNotification))
    application(NSApp, open: urls)
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    let deadline = Date().addingTimeInterval(15)
    while waitsForFinder(self) || sessionView?.firstFrameTime == nil {
      guard Date() < deadline else { fatalError("Reader did not start") }
      _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
    }
    let primary = sessionView!
    precondition(hasMacStatusItems(primary))
    let visible = NSApp.windows.compactMap { $0 as? ExactWindow }.filter { $0.isVisible }
    precondition(
      visible.count == urls.count && visible.allSatisfy { $0.sessionView?.startURL == "/read" })
    precondition(!keptWindow.active && NSApp.activationPolicy() == .regular)
    window!.performClose(nil)
    precondition(primary.retired)
  }
}
