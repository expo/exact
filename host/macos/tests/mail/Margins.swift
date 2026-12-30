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
    func spans(_ name: String, _ left: CGFloat, _ right: CGFloat) -> Bool {
      let row = frame(name)
      return abs(row.minX - left) < 0.01 && abs(row.maxX - right) < 0.01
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
        // AppKit leaves the content view's own guide in window points as the page zooms.
        return guide.width > 0 && spans("title", guide.minX, guide.maxX)
          && spans("description", guide.minX, guide.maxX)
          && spans("extra", x + 40, host.bounds.maxX - 40)
          && (x == 0 || host.pageZoom.factor != 1
            || frame("heading").minX == windowMargins.frame.minX)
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
    // The guide of a view inside the page keeps its spacing in page points.
    for (name, factor) in [("larger", 1.25), ("smaller", 0.5)] {
      press(name)
      wait { host.pageZoom.factor == factor }
      check(336)
    }
  }
}
