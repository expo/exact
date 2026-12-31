extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView, macCoreOffMain == expectsWorker else {
      fatalError("wrong session")
    }
    func wait(_ reason: String, _ ready: () -> Bool) {
      let limit = Date().addingTimeInterval(5)
      while !ready() {
        if Date() >= limit { fatalError(reason) }
        _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.02))
      }
    }
    func id(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func key(_ chars: String, _ code: UInt16, _ expected: String, line: UInt = #line) {
      window.sendEvent(
        NSEvent.keyEvent(
          with: .keyDown, location: .zero, modifierFlags: code > 110 ? [.function] : [],
          timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
          context: nil, characters: chars, charactersIgnoringModifiers: chars,
          isARepeat: false, keyCode: code)!)
      wait("key pending") { !host.shortcutInput.hasPendingKey }
      if code == 36 { wait("remove Code") { id("Code") == nil } }
      let actual = host.activeFocusedMacNodeId().flatMap { host.testIds[$0] } ?? "none"
      if actual != expected { fatalError("line \(line) expected \(expected), got \(actual)") }
    }
    func arrow(_ input: NSEvent.SpecialKey, _ code: UInt16, _ expected: String, line: UInt = #line)
    {
      key(String(input.unicodeScalar), code, expected, line: line)
    }
    wait("load") { id("after") != nil }
    _ = NSApp.nextEvent(matching: .any, until: nil, inMode: .default, dequeue: false)
    window.layoutIfNeeded()
    window.becomeKey()
    guard host.focusMacNodeById(id("before")!, notifyEngine: true) else { fatalError("before") }
    key("\t", 48, "Code")
    arrow(.home, 115, "Bold")
    arrow(.downArrow, 125, "Code")
    arrow(.end, 119, "Color")
    arrow(.downArrow, 125, "Color")
    key("c", 8, "Code")
    key("o", 31, "Code")
    key("l", 37, "Color")
    if host.snapshot?.text(id("selected")!) != "Code" { fatalError("focus changed selection") }
    key(" ", 49, "Color")
    wait("press") { host.snapshot?.text(id("selected")!) == "Color" }
    arrow(.upArrow, 126, "Code")
    key("\r", 36, "Color")
    key("\t", 48, "Folder")
    arrow(.rightArrow, 124, "Folder")
    wait("open") { id("Notes") != nil }
    arrow(.rightArrow, 124, "Notes")
    arrow(.leftArrow, 123, "Folder")
    arrow(.leftArrow, 123, "Folder")
    wait("close") { id("Notes") == nil }
    key("r", 15, "Readme")
    key("\t", 48, "after")
    if host.keyGroups.rank(id("apple")!, host.snapshot!) != nil { fatalError("popup took Tab") }
  }
}
