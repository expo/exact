private final class Magnification: NSEvent {
  var point = NSPoint.zero
  var number = 0
  var fingers = NSEvent.Phase.began
  var delta: CGFloat = 0
  override var type: NSEvent.EventType { .magnify }
  override var locationInWindow: NSPoint { point }
  override var windowNumber: Int { number }
  override var window: NSWindow? { nil }
  override var phase: NSEvent.Phase { fingers }
  override var magnification: CGFloat { delta }
  override var modifierFlags: NSEvent.ModifierFlags { [] }
}

extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fatalError("No window") }
    func id(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func expect(_ value: String) {
      let deadline = Date().addingTimeInterval(10)
      while id("count").flatMap({ host.snapshot?.text($0) }) != value {
        precondition(
          Date() < deadline, "Waiting for \(value), saw \(host.snapshot!.text(id("count")!))")
        RunLoop.main.run(until: Date().addingTimeInterval(0.01))
      }
    }
    expect("0 0 100")
    if !window.isKeyWindow { window.becomeKey() }
    let view = host.views[id("grid")!]!
    let at = view.convert(NSPoint(x: 120, y: 80), to: nil)
    let input = host.pointerInput
    func step(_ phase: NSEvent.Phase, _ delta: CGFloat = 0) {
      let event = Magnification()
      event.number = window.windowNumber
      event.point = at
      event.fingers = phase
      event.delta = delta
      window.sendEvent(event)
    }
    let skip = host.views[id("skip")!]!
    let ignored = skip.convert(NSPoint(x: 40, y: 40), to: nil)
    let intercepted = input.pinch.magnify(input, host, .began, 0, ignored)
    let mouse = [NSEvent.EventType.leftMouseDown, .leftMouseDragged, .leftMouseUp].map { type in
      input.route(
        host,
        NSEvent.mouseEvent(
          with: type, location: type == .leftMouseDown ? at : NSPoint(x: at.x + 60, y: at.y),
          modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
          windowNumber: window.windowNumber, context: nil, eventNumber: 1, clickCount: 1,
          pressure: 0.5)!)
    }
    precondition((host.views[id("row")!] as? SceneBoxView)?.pointerTarget.swipes == true)
    precondition(!intercepted && !mouse.contains(true))
    step(.began)
    step(.changed, 0.06)
    step(.ended)
    step(.began)
    step(.changed, 0.2)
    step(.changed, 0.25)
    expect("1 0 150")
    let point = host.pointerRoot.convert(at, from: nil)
    let focus = "\(Int(point.x.rounded())) \(Int(point.y.rounded()))"
    precondition(host.snapshot?.text(id("focus")!) == focus)
    step(.ended)
    expect("1 1 150")
    step(.began)
    step(.changed, -0.5)
    expect("2 1 50")
    step(.cancelled)
    expect("2 2 100")
    step(.began)
    step(.changed, 0.2)
    step(.changed, 0.25)
    step(.ended, -0.2)
    expect("3 3 120")
    precondition(host.snapshot?.text(id("previous")!) == "150")
    precondition(host.snapshot?.text(id("focus")!) == focus)
  }
}
