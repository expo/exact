extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let host = sessionView else { fatalError("missing session") }
    func until(_ label: String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(10)
      while !ready() {
        guard Date() < deadline else { fatalError(label) }
        _ = RunLoop.main.run(mode: .default, before: deadline)
      }
    }
    until("mount") { host.firstFrameTime != nil }
    let dialogs = host.dialogHostStorage as! MacDialogHost
    func press(_ name: String, mouse: NSEvent? = nil) {
      let id = host.testIds.first { $0.value == name }!.key
      precondition(host.performAccessiblePress(id, mouse: mouse), name)
    }
    let said = host.testIds.first { $0.value == "said" }!.key
    var expected = "Said"
    func check(_ name: String, _ event: String) {
      press(name)
      if event != "-" { expected += " " + event }
      until("\(name) expected \(expected)") { host.snapshot?.text(said) == expected }
      precondition(dialogs.openDialogIds.count == (expected.hasSuffix(" open") ? 1 : 0), name)
    }
    let cases = CASES
    for line in cases.split(separator: "\n") where !line.hasPrefix("#") {
      let fields = line.split(separator: "\t")
      for (button, event) in zip(fields[1].split(separator: " "), fields[2].split(separator: " ")) {
        check(String(button), String(event))
      }
      if !dialogs.openDialogIds.isEmpty { check("Hide", "closed") }
    }
    if IS_AUTO {
      check("First", "open")
      func mouse(_ type: NSEvent.EventType, _ number: Int) -> NSEvent {
        let event = NSEvent.mouseEvent(
          with: type, location: NSPoint(x: 90, y: 20), modifierFlags: [],
          timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: host.window!.windowNumber,
          context: nil, eventNumber: number, clickCount: 1, pressure: 0)!
        NSApp.postEvent(event, atStart: true)
        return NSApp.nextEvent(
          matching: [.leftMouseDown, .leftMouseUp], until: .distantPast, inMode: .default,
          dequeue: true)!
      }
      func dismiss(_ number: Int) {
        _ = mouse(.leftMouseDown, number)
        dialogs.popoverClosedByPlatform(dialogs.openDialogIds.first!)
      }
      dismiss(1)
      press("Second", mouse: mouse(.leftMouseUp, 1))
      precondition(dialogs.openDialogIds.isEmpty, "dismissal click reopened the popover")
      press("First")
      dismiss(2)
      _ = mouse(.leftMouseUp, 2)
      _ = mouse(.leftMouseDown, 3)
      press("Second", mouse: mouse(.leftMouseUp, 3))
      precondition(!dialogs.openDialogIds.isEmpty, "a new click failed to reopen the popover")
      dismiss(4)
      press("First")
      precondition(
        !dialogs.openDialogIds.isEmpty, "an independent press failed to reopen the popover")
    }
  }
}
