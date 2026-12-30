extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fatalError("missing window") }
    func id(_ name: String) -> UInt32 { host.testIds.first { $0.value == name }!.key }
    func text(_ name: String) -> String? { host.snapshot?.text(id(name)) }
    func press(_ name: String) { precondition(host.performAccessiblePress(id(name))) }
    func until(_ what: String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(10)
      while !ready() {
        if Date() > deadline {
          fatalError(
            "waiting for \(what), selection \(text("selection") ?? "-"), editor \(text("readout") ?? "-"), ticket \(host.editorData.departure?.ticket ?? 0), sheets \(window.sheets.count)"
          )
        }
        _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
    }
    func selected(_ name: String) -> Bool {
      host.views[id(name)]?.isAccessibilitySelected() == true
    }
    func answer(_ choice: String) {
      until(choice) { host.editorData.departure != nil }
      let question = host.editorData.departure!
      precondition(selected("a") && !selected("b"))
      press("c")
      precondition(host.editorData.departure === question && window.sheets.count <= 1)
      precondition(text("selection") == "/notes/1" && text("readout") == "Note 1: Draft")
      if choice == "Escape" {
        let sheet = question.alert.window
        let escape = NSEvent.keyEvent(
          with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0,
          windowNumber: sheet.windowNumber, context: nil, characters: "\u{1b}",
          charactersIgnoringModifiers: "\u{1b}", isARepeat: false, keyCode: 53)!
        precondition(sheet.performKeyEquivalent(with: escape), "Escape must keep the draft")
      } else {
        question.alert.buttons.first { $0.title == choice }!.performClick(nil)
      }
      until("dismissal") { window.sheets.isEmpty && host.editorData.departure == nil }
    }
    window.setContentSize(NSSize(width: 900, height: 600))
    until("sidebar") { host.testIds.values.contains("a") }
    press("a")
    until("first editor") { host.testIds.values.contains("title") && selected("a") }
    precondition(host.deliverFieldText(nodeId: id("title"), value: "Draft"))
    until("edit") { text("readout") == "Note 1: Draft" }
    let visit = host.snapshot!.entries.last!.visit
    for choice in ["Keep Editing", "Escape"] {
      press("b")
      answer(choice)
      precondition(
        host.snapshot!.entries.last!.visit == visit && text("readout") == "Note 1: Draft")
    }
    press("b")
    answer("Discard")
    until("second editor") { text("selection") == "/notes/2" }
    precondition(host.snapshot!.entries.last!.visit != visit && selected("b") && !selected("a"))
    press("a")
    until("clean selection") { text("selection") == "/notes/1" }
    precondition(window.sheets.isEmpty)
    precondition(!window.isVisible)
  }
}
