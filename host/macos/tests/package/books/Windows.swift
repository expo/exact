extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try! FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: root) }
    func book(_ name: String) -> URL {
      let url = root.appendingPathComponent(name)
      try! Data(name.utf8).write(to: url)
      return url
    }
    func until(_ label: String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(15)
      while !ready() {
        if Date() >= deadline {
          fatalError("Waiting for \(label), found \(windows().count) windows")
        }
        _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
    }
    func windows() -> [ExactWindow] {
      NSApp.windows.compactMap { $0 as? ExactWindow }.filter { $0.isVisible }
    }
    func inspect(_ window: ExactWindow) -> String {
      let view = window.sessionView!
      func node(_ name: String) -> UInt32? {
        view.testIds.first { $0.value == name }?.key
      }
      until("reader route") { node("inspect") != nil }
      precondition(view.performAccessiblePress(node("inspect")!))
      func result() -> String? { node("result").flatMap { view.snapshot?.text($0) } }
      until("book contents") { result() != nil && result() != "Reader" }
      return result()!
    }
    let first = book("one.epub")
    let second = book("two.EPUB")
    applicationWillFinishLaunching(
      Notification(name: NSApplication.willFinishLaunchingNotification))
    application(NSApp, open: [first, second])
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    until("two books on launch") { windows().count == 2 }
    let pair = windows()
    precondition(pair[0].frame.origin != pair[1].frame.origin, "Books overlap exactly")
    let closed = inspect(pair[0])
    pair[0].close()
    let survivor = inspect(pair[1])
    precondition(Set([closed, survivor]) == ["one.epub", "two.EPUB"])
    application(NSApp, open: [book("three.epub"), book("four.epub")])
    until("two more books") { windows().count == 3 }
    let others = windows().filter { $0 !== pair[1] }
    precondition(Set(others.map(inspect)) == ["three.epub", "four.epub"])
    let live = Set(windows())
    application(NSApp, open: [root.appendingPathComponent("missing.epub")])
    until("file error") { live.contains { $0.attachedSheet != nil } }
    precondition(Set(windows()) == live)
    for window in live {
      if let sheet = window.attachedSheet { window.endSheet(sheet) }
    }
    for url in [first, second] {
      precondition(try! Data(contentsOf: url) == Data(url.lastPathComponent.utf8))
    }
  }
}
