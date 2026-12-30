extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView, macCoreOffMain == expectsWorker
    else { fatalError("missing window or wrong owner") }
    window.setContentSize(NSSize(width: 960, height: 640))
    func id(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func frame(_ name: String) -> CGRect {
      guard let view = id(name).flatMap({ host.views[$0] }) else { return .zero }
      return view.convert(view.bounds, to: host)
    }
    func press(_ name: String) { precondition(host.performAccessiblePress(id(name)!)) }
    func wait(_ ready: () -> Bool, line: Int = #line) {
      let end = Date().addingTimeInterval(5)
      while !ready() {
        if Date() > end {
          let frames = ["library", "heading", "article", "title", "description", "extra"].map(frame)
          try! "line \(line) \(frames)".write(
            toFile: "report.json", atomically: true, encoding: .utf8)
          preconditionFailure()
        }
        _ = RunLoop.main.run(mode: .default, before: end)
      }
    }
    wait { id("open") != nil && host.bounds.width == 960 }
    press("open")
    // The presenter can flatten an unpainted page. Give AppKit an independent
    // view at the expected split position to measure the guide.
    let reference = NSView()
    host.addSubview(reference, positioned: .below, relativeTo: nil)
    let margins = reference.layoutMarginsGuide
    let windowMargins = host.layoutMarginsGuide
    func check(_ x: CGFloat) {
      reference.frame = CGRect(x: x, y: 0, width: host.bounds.width - x, height: host.bounds.height)
      host.layoutSubtreeIfNeeded()
      wait {
        let guide = reference.convert(margins.frame, to: host)
        return guide.width > 0 && frame("title").minX == guide.minX
          && frame("title").maxX == guide.maxX && frame("description").minX == guide.minX
          && frame("description").maxX == guide.maxX && frame("extra").minX == x + 40
          && frame("extra").maxX == host.bounds.maxX - 40
          && (x == 0 || frame("heading").minX == windowMargins.frame.minX)
      }
    }
    check(320)
    var stops: [NSView] = []
    host.routeDividers.appendStops(to: &stops, in: window)
    precondition(stops.first?.accessibilityPerformIncrement() == true)
    check(336)
    host.additionalSafeAreaInsets = NSEdgeInsets(top: 0, left: 12, bottom: 0, right: 6)
    check(336)
    press("hide")
    check(0)
    press("show")
    check(336)
  }
}
