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
    let link = URL(string: "books-demo://library")!
    let linked = "/read?source=books-demo%3A%2F%2Flibrary"
    func launch(_ urls: [URL]) {
      applicationWillFinishLaunching(
        Notification(name: NSApplication.willFinishLaunchingNotification))
      application(NSApp, open: urls)
      precondition(
        documents.opened == urls.filter { $0 == note }, "AppKit did not receive the text file")
      applicationDidFinishLaunching(
        Notification(name: NSApplication.didFinishLaunchingNotification))
    }
    func snapshots() -> Int {
      (0..<getdtablesize()).filter { fd in
        var info = stat()
        return fstat(fd, &info) == 0 && info.st_mode & S_IFMT == S_IFREG && info.st_nlink == 0
      }.count
    }
    switch CommandLine.arguments.last {
    case "--link":
      launch([book("one.epub"), link])
      until("book and link on launch") { windows().count == 2 }
      let library = windows().first { $0.sessionView?.startURL == linked }!
      precondition(inspect(library) == "Library")
      precondition(inspect(windows().first { $0 !== library }!) == "one.epub")
      return
    case "--note", "--missing":
      let missing = CommandLine.arguments.last == "--missing"
      launch([missing ? root.appendingPathComponent("missing.epub") : note])
      until("library on launch") { started && !waitsForFinder(self) }
      precondition(windows().map { $0.sessionView!.startURL } == ["/"])
      precondition((windows()[0].attachedSheet != nil) == missing)
      return
    default: break
    }
    let first = book("one.epub")
    let second = book("two.EPUB")
    launch([first, note, second])
    until("two books on launch") { windows().count == 2 }
    let pair = windows()
    precondition(pair[0].frame.origin != pair[1].frame.origin, "Books overlap exactly")
    precondition(Set(pair.map(\.title)) == ["one.epub", "two.EPUB"])
    let closed = inspect(pair[0])
    until("page title") { pair[0].title == "Reading \(closed)" }
    precondition(snapshots() == 2)
    pair[0].close()
    until("released snapshot") { snapshots() == 1 }
    let survivor = inspect(pair[1])
    precondition(Set([closed, survivor]) == ["one.epub", "two.EPUB"])
    application(NSApp, open: [book("three.epub"), book("four.epub")])
    until("two more books") { windows().count == 3 }
    let others = windows().filter { $0 !== pair[1] }
    precondition(Set(others.map(inspect)) == ["three.epub", "four.epub"])
    let readers = Set(windows())
    application(NSApp, open: [book("five.epub"), link])
    until("book and protocol link") { windows().count == readers.count + 2 }
    let new = windows().filter { !readers.contains($0) }
    let address = new.first {
      $0.sessionView?.startURL == linked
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
