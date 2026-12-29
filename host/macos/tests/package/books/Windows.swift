final class OtherDocuments: NSDocumentController {
  var opened: [URL] = []
  override func openDocument(
    withContentsOf url: URL, display: Bool,
    completionHandler: @escaping (NSDocument?, Bool, Error?) -> Void
  ) {
    if display { opened.append(url) }
    completionHandler(nil, false, nil)
  }
}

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
    let documents = OtherDocuments()
    precondition(NSDocumentController.shared === documents)
    let note = book("notes.txt")
    let first = book("one.epub")
    let second = book("two.EPUB")
    applicationWillFinishLaunching(
      Notification(name: NSApplication.willFinishLaunchingNotification))
    application(NSApp, open: [first, note, second])
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    until("two books on launch") { windows().count == 2 }
    precondition(documents.opened == [note], "AppKit did not receive the text file")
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
    let readers = Set(windows())
    let link = URL(string: "books-demo://library")!
    application(NSApp, open: [book("five.epub"), link])
    until("book and protocol link") { windows().count == readers.count + 2 }
    let new = windows().filter { !readers.contains($0) }
    let address = new.first {
      $0.sessionView?.startURL == "/read?source=books-demo%3A%2F%2Flibrary"
    }
    precondition(address != nil && inspect(address!) == "Library")
    precondition(inspect(new.first { $0 !== address }!) == "five.epub")

    let live = Set(windows())
    application(NSApp, open: [root.appendingPathComponent("missing.epub")])
    until("file error") { live.contains { $0.attachedSheet != nil } }
    application(NSApp, open: [root.appendingPathComponent("another.epub")])
    until("second error on a free window") { live.filter { $0.attachedSheet != nil }.count == 2 }
    for window in live where window.attachedSheet == nil {
      window.beginSheet(NSWindow(), completionHandler: nil)
    }
    var standalone = false
    RunLoop.main.perform(inModes: [.modalPanel]) {
      MainActor.assumeIsolated {
        standalone = NSApp.modalWindow?.isSheet == false
        NSApp.abortModal()
      }
    }
    application(NSApp, open: [root.appendingPathComponent("busy.epub")])
    until("standalone error") { !waitsForFinder(self) }
    precondition(standalone && Set(windows()) == live)
    for window in live {
      if let sheet = window.attachedSheet { window.endSheet(sheet) }
    }
    for url in [first, second] {
      precondition(try! Data(contentsOf: url) == Data(url.lastPathComponent.utf8))
    }
  }
}
