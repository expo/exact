extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fatalError("no window") }
    window.layoutIfNeeded()
    window.displayIfNeeded()
    if !window.isKeyWindow { window.becomeKey() }
    let report = host.testIds.first { $0.value == "report" }!.key
    for (x, inside) in [(30, true), (180, false)] {
      let point = host.pointerRoot.convert(NSPoint(x: x, y: 25), to: nil)
      let event = NSEvent.mouseEvent(
        with: .mouseMoved, location: point, modifierFlags: [.shift], timestamp: 1,
        windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 0,
        pressure: 0)!
      host.mouseMoved(with: event)
      let expected =
        "\(inside) pad mouse 1 1 true true \(x) 25 \(x) 25 0 0 -1 0 0 1 false false false false false"
      let limit = Date().addingTimeInterval(8)
      while host.snapshot?.text(report) != expected {
        guard Date() < limit else { fatalError("got \(host.snapshot?.text(report) ?? "")") }
        _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
    }
  }
}
