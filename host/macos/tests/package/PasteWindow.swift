let fixtureAppActive = true
let fixtureBoardName = "org.example.paste.\(ProcessInfo.processInfo.processIdentifier)"

/// Counts the reads and keeps the test away from the person's clipboard.
extension NSPasteboard {
  nonisolated(unsafe) static var reads = 0
  @objc class func fixtureBoard() -> NSPasteboard {
    reads += 1
    return NSPasteboard(name: .init(fixtureBoardName))
  }
}

extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    guard let window, let host = sessionView else { fatalError("Missing window") }
    method_exchangeImplementations(
      class_getClassMethod(NSPasteboard.self, #selector(getter: NSPasteboard.general))!,
      class_getClassMethod(NSPasteboard.self, #selector(NSPasteboard.fixtureBoard))!)
    let board = NSPasteboard(name: .init(fixtureBoardName))
    defer { board.releaseGlobally() }
    func require(_ held: Bool, _ why: String) {
      if !held { fatalError(why) }
    }
    func label(_ id: String) -> String? {
      guard let node = host.testIds.first(where: { $0.value == id })?.key else { return nil }
      return host.snapshot?.text(node)
    }
    func until(_ expected: String) {
      let deadline = Date().addingTimeInterval(15)
      while label("status") != expected {
        require(Date() < deadline, "\(label("status") ?? "nil") is not \(expected)")
        _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
    }
    func holds(_ items: [[NSPasteboard.PasteboardType: String]]) {
      board.clearContents()
      board.writeObjects(
        items.map { values in
          let item = NSPasteboardItem()
          for (type, value) in values { item.setString(value, forType: type) }
          return item
        })
    }
    // The host installs a window's menu commands when the window becomes key.
    window.becomeKey()
    func openFromClipboard() {
      let file = NSApp.mainMenu!.items.first { $0.submenu?.title == "File" }?.submenu
      guard let file, let paste = file.items.firstIndex(where: { $0.title == "Paste" }) else {
        fatalError("The File menu has no Paste command")
      }
      file.performActionForItem(at: paste)
    }
    until("Ready")
    func fields(_ view: NSView) -> Bool {
      view is NSTextField || view is NSTextView || view.subviews.contains(where: fields)
    }
    require(!fields(window.contentView!), "the page has a text field")

    let copy = Process()
    copy.executableURL = URL(fileURLWithPath: "/usr/bin/osascript")
    copy.arguments = [
      "-l", "JavaScript", "-e",
      """
      ObjC.import('AppKit')
      const board = $.NSPasteboard.pasteboardWithName('\(fixtureBoardName)')
      board.clearContents
      board.setStringForType('https://example.org/film?t=9', 'public.utf8-plain-text')
      """,
    ]
    try! copy.run()
    copy.waitUntilExit()
    require(copy.terminationStatus == 0, "the other process did not copy")
    openFromClipboard()
    until("https://example.org/film?t=9")

    let reads = NSPasteboard.reads
    require(
      host.performAccessiblePress(host.testIds.first { $0.value == "later" }!.key), "no timer")
    until("Refused")
    require(NSPasteboard.reads == reads, "a timer read the clipboard")

    let limit = 1 << 20
    let accepted = String(repeating: "é", count: limit / 2)
    for (items, expected) in [
      ([], "No text"),
      ([[.string: ""]], "No text"),
      ([[.fileURL: "file:///tmp/film.mov"]], "No text"),
      ([[.png: ""], [.string: "npm run build\n"]], "npm run build\n"),
      ([[.URL: "https://example.org/only"]], "https://example.org/only"),
      ([[.string: accepted]], accepted),
      ([[.string: accepted + "a"]], "Refused"),
    ] as [([[NSPasteboard.PasteboardType: String]], String)] {
      // The status changes twice, so a wait cannot end on the last answer.
      holds([[.string: "between"]])
      openFromClipboard()
      until("between")
      holds(items)
      openFromClipboard()
      until(expected)
    }
  }
}
