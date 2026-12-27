extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView, !macCoreOffMain else {
      fatalError("no direct window")
    }
    let deadline = Date().addingTimeInterval(15)
    while !host.testIds.values.contains("photo") {
      precondition(Date() < deadline, "missing pan target")
      _ = RunLoop.main.run(mode: .default, before: deadline)
    }
    if !window.isKeyWindow { window.becomeKey() }
    func id(_ name: String) -> UInt32 { host.testIds.first { $0.value == name }!.key }
    let photo = host.views[id("photo")]!
    func drag(_ dx: CGFloat, _ dy: CGFloat, cancel: Bool = false) {
      let origin = photo.convert(NSPoint(x: 100, y: 20), to: nil)
      func send(_ type: NSEvent.EventType, _ x: CGFloat, _ y: CGFloat) {
        window.sendEvent(
          NSEvent.mouseEvent(
            with: type, location: NSPoint(x: origin.x + x, y: origin.y - y), modifierFlags: [],
            timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
            context: nil, eventNumber: 1, clickCount: 1, pressure: type == .leftMouseUp ? 0 : 0.5)!)
      }
      send(.leftMouseDown, 0, 0)
      send(.leftMouseDragged, 0, 10)
      send(.leftMouseDragged, dx, dy)
      send(.leftMouseDragged, 40, 120)
      send(.leftMouseDragged, 40, 190)
      if cancel { window.resignKey() }
      send(.leftMouseUp, 40, 190)
      if cancel { window.becomeKey() }
    }
    drag(44, 10)
    drag(0, 44, cancel: true)
    drag(0, 44)
    let log = host.snapshot?.text(id("log")) ?? ""
    let releases = log.split(separator: " ")
    func matches(_ item: Substring, _ clause: String, _ x: Double, _ y: Double) -> Bool {
      let values = item.split(separator: "/")
      guard values.count == 3, values[0] == clause,
        let dx = Double(values[1]), let dy = Double(values[2])
      else { return false }
      return abs(dx - x) < 0.001 && abs(dy - y) < 0.001
    }
    guard releases.count == 2, matches(releases[0], "1", -4, 180),
      matches(releases[1], "2", 40, 146)
    else { fatalError("unexpected releases \(log)") }
  }
}
