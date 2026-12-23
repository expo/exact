extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let host = sessionView, let window else { fatalError("missing window") }
    func until(_ label: String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(10)
      while !ready() {
        guard Date() < deadline else { fatalError("waiting for \(label) \(host.sessionError())") }
        _ = RunLoop.main.run(mode: .default, before: deadline)
      }
    }
    func find(_ name: String) -> UInt32 {
      guard let id = host.testIds.first(where: { $0.value == name })?.key else { fatalError(name) }
      return id
    }
    until("first frame") { host.firstFrameTime != nil }
    guard let dialogs = host.dialogHostStorage as? MacDialogHost else { fatalError("no dialogs") }
    let button = host.views[find("b")]!
    let link = host.views[find("helpa")]!
    func hover(_ view: NSView) {
      let point = NSPoint(x: view.bounds.midX, y: view.bounds.midY)
      host.updatePointerTarget(windowPoint: view.convert(point, to: nil))
    }
    func shown(_ label: String, at anchor: NSView) {
      let id = find("tip" + label)
      let rect = window.convertToScreen(anchor.convert(anchor.bounds, to: nil))
      until("anchored hint " + label) {
        guard dialogs.openDialogIds == [id], let content = host.views[id], !content.isHidden,
          let panel = content.window, panel !== window, panel.isVisible
        else { return false }
        return panel.frame.minX <= rect.midX && panel.frame.maxX >= rect.midX
      }
    }
    hover(link)
    host.leavePointer()
    hover(button)
    precondition(dialogs.openDialogIds.isEmpty)
    shown("b", at: button)
    host.leavePointer()
    precondition(dialogs.openDialogIds.isEmpty && dialogs.presentedCount == 1)
    precondition(window.makeFirstResponder(link))
    shown("a", at: link)
    let escape = NSEvent.keyEvent(
      with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0,
      windowNumber: window.windowNumber, context: nil, characters: "\u{1B}",
      charactersIgnoringModifiers: "\u{1B}", isARepeat: false, keyCode: 53)!
    window.sendEvent(escape)
    until("Escape") { dialogs.openDialogIds.isEmpty }
    precondition(window.firstResponder === link)
    precondition(window.makeFirstResponder(button))
    shown("b", at: button)
    precondition(window.makeFirstResponder(host))
    until("focus loss") { dialogs.openDialogIds.isEmpty }
    hover(button)
    shown("b", at: button)
    precondition(host.performAccessiblePress(find("b")))
    until("press") { host.snapshot?.text(find("saves")) == "1" }
    precondition(dialogs.openDialogIds.isEmpty)
  }
}
