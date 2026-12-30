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
    // AppKit dispatches a click only in a window that is on the screen list.
    window.orderFront(nil)
    // The space below the rows of a list, or all of an empty one.
    func click(_ name: String) -> NSView {
      let list = macListKeyView(host.views[find(name)!]!)!
      let area = list.enclosingScrollView!
      let point = area.convert(
        NSPoint(x: area.bounds.midX, y: area.isFlipped ? area.bounds.maxY - 8 : 8), to: nil)
      for type in [NSEvent.EventType.leftMouseDown, .leftMouseUp] {
        window.sendEvent(
          NSEvent.mouseEvent(
            with: type, location: point, modifierFlags: [],
            timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
            context: nil, eventNumber: 1, clickCount: 1, pressure: 1)!)
      }
      guard window.firstResponder === list else {
        fatalError("A click in \(name) left the focus on \(window.firstResponder!)")
      }
      return list
    }
    let source = click("source")
    let copy = #selector(NSText.copy(_:))
    guard !source.responds(to: copy) else { fatalError("Copy while its button is disabled") }
    guard host.views[find("unlock")!]!.accessibilityPerformPress() else { fatalError("Unlock") }
    until("unlocked") { source.responds(to: copy) }
    let paste = #selector(NSText.paste(_:))
    let item = NSApp.mainMenu!.items.compactMap(\.submenu).flatMap(\.items).first {
      $0.action == paste
    }!
    guard !source.responds(to: paste), source.tryToPerform(copy, with: nil)
    else { fatalError("Source commands") }
    until("public copy") { board.string(forType: .string) == "One = 1\nTwo = 2" }
    let list = click("target")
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
      !list.responds(to: paste), !source.responds(to: copy)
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
