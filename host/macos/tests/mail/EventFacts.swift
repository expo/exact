extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fatalError("missing window") }
    func find(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func seen() -> String? { find("seen").flatMap { host.snapshot?.text($0) } }
    func expect(_ value: String) {
      let deadline = Date().addingTimeInterval(5)
      while seen() != value {
        guard Date() < deadline else { fatalError("expected \(value), got \(seen() ?? "nil")") }
        RunLoop.main.run(mode: .default, before: deadline)
      }
    }
    if !window.isKeyWindow { window.becomeKey() }
    expect("")
    let button = host.views[find("save")!]!
    func mouse(_ type: NSEvent.EventType, _ x: Int, _ y: Int) {
      let p = button.convert(NSPoint(x: x, y: y), to: nil)
      window.sendEvent(
        NSEvent.mouseEvent(
          with: type, location: p, modifierFlags: [.capsLock],
          timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
          context: nil, eventNumber: 1, clickCount: 1, pressure: 0)!)
    }
    mouse(.leftMouseDown, 20, 20)
    expect("down icon true 1x1 0,0 true false")
    mouse(.leftMouseDragged, 28, 24)
    expect("move save true 1x1 8,4 true false")
    mouse(.leftMouseUp, 30, 21)
    expect("up save true 1x1 2,-3 true false")
    mouse(.leftMouseDown, 20, 20)
    mouse(.leftMouseUp, 20, 20)
    expect("icon [mouse] false true false")

    func key(_ text: String, _ code: UInt16, _ flags: NSEvent.ModifierFlags = []) {
      window.sendEvent(
        NSEvent.keyEvent(
          with: .keyDown, location: .zero, modifierFlags: flags,
          timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
          context: nil, characters: text, charactersIgnoringModifiers: text, isARepeat: false,
          keyCode: code)!)
    }
    precondition(window.makeFirstResponder(button))
    key("\r", 36)
    expect("save [] false false false")
    precondition(window.makeFirstResponder(host.views[find("query")!]))
    key("A", 0, [.capsLock])
    expect("A query true true false")
    key("b", 11, [.numericPad])
    expect("b query false false false")
  }
}
