extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else {
      fatalError("wrong session")
    }
    func id(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func text(_ name: String) -> String? { id(name).flatMap { host.snapshot?.text($0) } }
    func until(_ step: String, _ ready: () -> Bool) {
      let limit = Date().addingTimeInterval(8)
      repeat {
        if Date() > limit {
          fatalError(
            "\(step), \(String(describing: window.firstResponder)), \(text("count") ?? "-"), \(text("note") ?? "-")"
          )
        }
        _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      } while !ready()
    }
    until("mount") { id("note") != nil && macEditsSettled(host) }
    if !window.isKeyWindow { window.becomeKey() }
    let scroll = host.views[id("note")!] as! SceneTextAreaScroll
    let area = scroll.textArea
    func key(_ value: String, _ code: UInt16, _ flags: NSEvent.ModifierFlags = .command) {
      let event = NSEvent.keyEvent(
        with: .keyDown, location: .zero, modifierFlags: flags,
        timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
        context: nil, characters: value, charactersIgnoringModifiers: value, isARepeat: false,
        keyCode: code)!
      if !window.performKeyEquivalent(with: event) { window.sendEvent(event) }
    }
    precondition(window.makeFirstResponder(area))
    let note = area.string
    area.insertText("x", replacementRange: NSRange(location: 0, length: 0))
    until("edit") { text("note") == "x" + note && macEditsSettled(host) }
    area.moveToEndOfDocument(nil)
    until("end") { area.visibleRect.minY > 0 }
    key("f", 3)
    until("open") { scroll.isFindBarVisible && window.firstResponder !== area }
    let query = window.firstResponder as! NSTextView
    query.selectAll(nil)
    query.insertText("needle", replacementRange: query.selectedRange())
    let last = NSRange(location: note.utf16.count - 5, length: 6)
    until("first") { query.string == "needle" && area.visibleRect.minY <= 0 }
    key("g", 5)
    until("second") { area.visibleRect.minY > 0 }
    key("G", 5, [.command, .shift])
    until("previous") { area.visibleRect.minY <= 0 }
    key("g", 5)
    until("next") { area.visibleRect.minY > 0 }
    key("\u{1B}", 53, [])
    until("dismiss") { !scroll.isFindBarVisible && window.firstResponder === area }
    precondition(area.selectedRange() == last && text("note") == "x" + note)
    area.insertText("q", replacementRange: area.selectedRange())
    until("replace") { text("note") == "x" + note.dropLast(6) + "q" }
    key("z", 6)
    until("undo replacement") { text("note") == "x" + note }
    key("z", 6)
    until("undo typing") { text("note") == note }
    area.setMarkedText(
      "ni", selectedRange: NSRange(location: 2, length: 0), replacementRange: area.selectedRange())
    key("f", 3)
    precondition(area.hasMarkedText() && !scroll.isFindBarVisible)
    area.unmarkText()
    precondition(window.makeFirstResponder(host))
    key("f", 3)
    until("collection") { text("count") == "Searches 1" }
  }
}
