extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    func check(_ ok: Bool, _ reason: String) {
      guard ok else {
        FileHandle.standardError.write(Data((reason + "\n").utf8))
        fatalError(reason)
      }
    }
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, !window.isVisible, let host = sessionView else {
      fatalError("expected an offscreen window")
    }
    func id(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func until(_ label: String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(10)
      while !ready() {
        guard Date() < deadline else { fatalError("waiting for \(label)") }
        RunLoop.main.run(mode: .default, before: deadline)
      }
    }
    until("the card") { id("card") != nil }
    window.becomeKey()
    exact_gesture_set_still(host.pointerInput.raw, false)
    let node = id("card")!
    let card = host.views[node]!
    let home = card.frame.minX
    let start = card.convert(CGPoint(x: 150, y: card.bounds.midY), to: nil)
    func send(_ type: NSEvent.EventType, _ dx: CGFloat) {
      window.sendEvent(
        NSEvent.mouseEvent(
          with: type, location: CGPoint(x: start.x + dx, y: start.y), modifierFlags: [],
          timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
          context: nil, eventNumber: 1, clickCount: 1, pressure: type == .leftMouseUp ? 0 : 0.5)!)
    }
    func distance() -> CGFloat { card.frame.minX - home }
    func result() -> String { host.snapshot!.text(id("result")!) }
    func change(_ name: String, _ clause: String) {
      check(host.performAccessiblePress(id(name)!), "missing \(name)")
      until(clause) { host.snapshot!.sideText(node, .gesture).contains(clause) }
    }
    func hold() {
      send(.leftMouseDown, 0)
      send(.leftMouseDragged, 48)
      check(distance() == 48, "dragged to \(distance())")
      change("short", "knee=40")
      check(distance() == 48, "retuned to \(distance())")
    }
    hold()
    send(.leftMouseUp, 48)
    until("rest") { distance() == 0 }
    check(result() == "R", "release at 48 with knee 40 gave '\(result())'")
    change("reset", "knee=64")
    hold()
    send(.leftMouseDragged, 48)
    check(distance() == 48, "stationary mouse at \(distance())")
    send(.leftMouseDragged, 58)
    check(abs(distance() - 50) < 0.01, "past the new knee at \(distance())")
    change("left", "swipe(left")
    check(distance() > 0, "the card snapped to rest")
    until("cancelled swipe") { distance() == 0 }
    send(.leftMouseDragged, -90)
    send(.leftMouseUp, -90)
    check(distance() == 0, "moved after cancellation")
    send(.leftMouseDown, 0)
    send(.leftMouseDragged, -48)
    send(.leftMouseUp, -48)
    until("one new swipe left") { result() == "RL" }
  }
}
