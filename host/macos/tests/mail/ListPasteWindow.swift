extension NSPasteboard {
  @objc class func cardBoard() -> NSPasteboard {
    NSPasteboard(name: .init("org.example.cards.\(ProcessInfo.processInfo.processIdentifier)"))
  }
}

extension NSApplication {
  @objc var cardAppActive: Bool { true }
}

extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView, macCoreOffMain == expectsWorker else {
      fatalError("Missing window or wrong engine")
    }
    // A background window cannot activate. Keep both commands on the fixture board.
    let general = class_getClassMethod(NSPasteboard.self, #selector(getter: NSPasteboard.general))!
    let named = class_getClassMethod(NSPasteboard.self, #selector(NSPasteboard.cardBoard))!
    let active = class_getInstanceMethod(
      NSApplication.self, #selector(getter: NSApplication.isActive))!
    let fixture = class_getInstanceMethod(
      NSApplication.self, #selector(getter: NSApplication.cardAppActive))!
    method_exchangeImplementations(general, named)
    method_exchangeImplementations(active, fixture)
    let board = NSPasteboard.general
    defer {
      board.releaseGlobally()
      method_exchangeImplementations(general, named)
      method_exchangeImplementations(active, fixture)
    }
    func find(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func text(_ name: String) -> String { find(name).flatMap { host.snapshot?.text($0) } ?? "" }
    func until(_ label: String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(10)
      while !ready() {
        if Date() > deadline { fatalError("\(label), log \(text("log"))") }
        _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
    }
    until("rows") { find("editOne") != nil }
    window.becomeKey()
    func focus(_ name: String) -> NSView {
      let list = macListKeyView(host.views[find(name)!]!)!
      guard window.makeFirstResponder(list) else { fatalError("Cannot focus \(name)") }
      return list
    }
    let source = focus("source")
    let paste = #selector(NSText.paste(_:))
    let item = NSApp.mainMenu!.items.compactMap(\.submenu).flatMap(\.items).first {
      $0.action == paste
    }!
    guard !source.responds(to: paste), source.tryToPerform(#selector(NSText.copy(_:)), with: nil)
    else { fatalError("Source commands") }
    until("public copy") { board.string(forType: .string) == "One = 1\nTwo = 2" }
    let list = focus("target")
    item.target = list
    item.menu!.update()
    guard item.isEnabled, NSApp.sendAction(paste, to: list, from: item) else {
      fatalError("Paste disabled on empty list")
    }
    item.target = nil
    until("private cards") {
      text("log") == "x-exact/card One:1 One = 1|x-exact/card Two:2 Two = 2"
    }
    board.clearContents()
    board.setString("Notes", forType: .string)
    guard list.tryToPerform(paste, with: nil) else { fatalError("Text paste") }
    until("replacement text") { text("log") == "Notes" }
    let chosen = text("chosen")
    guard Set(chosen.split(separator: ",")) == ["One", "Two"] else {
      fatalError("Selection before editing: \(chosen)")
    }
    let title = macFocusTargetView(host.views[find("editOne")!]!)
    guard window.makeFirstResponder(title), let editor = window.firstResponder as? NSTextView,
      !list.responds(to: paste), !source.responds(to: #selector(NSText.copy(_:)))
    else { fatalError("Field commands") }
    editor.selectAll(nil)
    editor.copy(nil)
    guard board.string(forType: .string) == "draft" else { fatalError("Field copy") }
    board.clearContents()
    board.setString("Title", forType: .string)
    editor.paste(nil)
    until("field paste") { editor.string == "Title" }
    guard text("log") == "Notes", text("chosen") == chosen else {
      fatalError("Field changed cards: \(text("log")), \(text("chosen"))")
    }
  }
}
