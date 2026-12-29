extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fatalError("No window") }
    func id(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func expect(_ value: String) {
      let deadline = Date().addingTimeInterval(10)
      while id("count").flatMap({ host.snapshot?.text($0) }) != value {
        precondition(Date() < deadline, "Waiting for \(value)")
        RunLoop.main.run(until: Date().addingTimeInterval(0.01))
      }
    }
    expect("0 0 100")
    if !window.isKeyWindow { window.becomeKey() }
    let view = host.views[id("grid")!]!
    let at = view.convert(NSPoint(x: 120, y: 80), to: nil)
    let input = host.pointerInput
    func step(_ phase: NSEvent.Phase, _ delta: CGFloat = 0) {
      precondition(input.pinch.magnify(input, host, phase, delta, at))
    }
    step(.began)
    step(.changed, 0.06)
    step(.ended)
    step(.began)
    step(.changed, 0.2)
    step(.changed, 0.25)
    expect("1 0 150")
    step(.ended)
    expect("1 1 150")
    step(.began)
    step(.changed, -0.5)
    expect("2 1 50")
    step(.cancelled)
    expect("2 2 100")
  }
}
