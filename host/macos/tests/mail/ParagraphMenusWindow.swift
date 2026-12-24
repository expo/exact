extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView, macCoreOffMain == expectsWorker else {
      fatalError("wrong session")
    }
    func find(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func text(_ name: String) -> String? { find(name).flatMap { host.snapshot?.text($0) } }
    func until(_ label: String, _ ready: () -> Bool) {
      let limit = Date().addingTimeInterval(10)
      while !ready() {
        if Date() > limit { fatalError("waiting for \(label)") }
        _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
    }
    func reader(_ name: String) -> MacParagraph {
      MacParagraph.reader(host.views[find(name)!] as! SceneTextView)!
    }
    func click(_ paragraph: MacParagraph, _ offset: Int, control: Bool = false) -> NSEvent {
      let rect = paragraph.firstRect(
        forCharacterRange: NSRange(location: offset, length: 1), actualRange: nil)
      precondition(rect.height > 0)
      return NSEvent.mouseEvent(
        with: control ? .leftMouseDown : .rightMouseDown,
        location: window.convertPoint(fromScreen: NSPoint(x: rect.midX, y: rect.midY)),
        modifierFlags: control ? .control : [], timestamp: ProcessInfo.processInfo.systemUptime,
        windowNumber: window.windowNumber, context: nil, eventNumber: 1, clickCount: 1,
        pressure: 1)!
    }
    until("mount") { find("sentence") != nil }
    window.alphaValue = 0
    window.makeKeyAndOrderFront(nil)
    window.becomeKey()
    window.layoutIfNeeded()
    let menus = host.menuHostStorage as! MacMenuHost
    let sentence = reader("sentence")
    precondition(window.makeFirstResponder(sentence))
    let book = NSRange(location: 3, length: 1)
    sentence.setSelectedRange(book)
    let board = NSPasteboard.withUniqueName()
    defer { board.releaseGlobally() }
    for (index, offset) in [3, 0, 0].enumerated() {
      precondition(sentence.selectedRange() == book)
      window.sendEvent(click(sentence, offset, control: index == 2))
      until("sentence menu") { menus.activeContextMenu != nil }
      let menu = menus.activeContextMenu!
      precondition(menu.items.map(\.title) == ["Save sentence"])
      precondition(text("target") == "first" && text("clicks") == String(index + 1))
      precondition(sentence.selectedRange() == book)
      if index == 0 {
        menu.performActionForItem(at: 0)
        until("saved sentence") { text("saved") == "first" }
      }
      menus.menuDidClose(menu)
      precondition(window.firstResponder === sentence && sentence.selectedRange() == book)
      board.declareTypes(sentence.writablePasteboardTypes, owner: nil)
      precondition(sentence.writeSelection(to: board, types: sentence.writablePasteboardTypes))
      precondition(board.string(forType: .string) == "本")
    }
    for name in ["plain", "system", "blocked", "missing"] {
      let view = reader(name)
      view.setSelectedRange(NSRange(location: 0, length: 4))
      let menu = view.menu(for: click(view, 1))
      if name == "blocked" || name == "missing" {
        precondition(menu == nil)
      } else {
        precondition(menu!.items.contains { $0.title.hasPrefix("Look Up") })
      }
      if name != "plain" { until(name) { text("target") == name } }
      precondition(menus.activeContextMenu == nil)
    }
    print(
      "Kept 本 through sentence actions, dismissal and Copy. Checked native and cancelled menus.")
  }
}
