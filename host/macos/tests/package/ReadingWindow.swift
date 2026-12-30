extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fatalError("Missing reading window") }
    func wait(_ message: String, _ ready: () -> Bool) {
      let end = Date().addingTimeInterval(15)
      while true {
        window.layoutIfNeeded()
        if ready() { return }
        precondition(Date() < end, message)
        RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
    }
    var views: [SceneNativeViewContainer] = []
    wait("Missing reading views") {
      views = host.views.values.compactMap { $0 as? SceneNativeViewContainer }
      return views.count == 2 && views.allSatisfy { $0.instance != nil && !$0.bounds.isEmpty }
    }
    views.sort { $0.convert($0.bounds, to: host).minY < $1.convert($1.bounds, to: host).minY }
    let button = host.views.first { host.snapshot?.name($0.key) == "東京" }!.value
    let point = NSPoint(x: 10, y: 15)
    func hit(_ view: NSView) -> NSView? {
      host.hitTest(view.convert(point, to: host.superview))
    }
    precondition(hit(views[1]) is NSTextView, "Paragraph lost selection")
    precondition(hit(views[0]) === button, "Label intercepted the button click")
    for type in [NSEvent.EventType.leftMouseDown, .leftMouseUp] {
      let event = NSEvent.mouseEvent(
        with: type, location: views[0].convert(point, to: nil), modifierFlags: [],
        timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
        context: nil, eventNumber: 1, clickCount: 1, pressure: 0)!
      if type == .leftMouseDown {
        button.mouseDown(with: event)
      } else {
        button.mouseUp(with: event)
      }
    }
    let visits = host.testIds.first { $0.value == "visits" }!.key
    wait("Expected one visit") { host.snapshot?.text(visits) == "Visits: 1" }
  }
}
