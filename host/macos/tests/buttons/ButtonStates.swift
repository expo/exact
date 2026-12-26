extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fatalError("missing window") }
    defer { window.orderOut(nil) }
    // A release build drops the message of `precondition`.
    func check(_ passed: Bool, _ message: String) {
      if !passed { fatalError(message) }
    }
    func view(_ name: String) -> NSView {
      guard let id = host.testIds.first(where: { $0.value == name })?.key,
        let view = host.views[id]
      else { fatalError("missing \(name)") }
      return view
    }
    func spinner(_ view: NSView) -> NSProgressIndicator? {
      view as? NSProgressIndicator ?? view.subviews.lazy.compactMap(spinner).first
    }
    func toolbarButton() -> NSButton {
      let items = window.toolbar?.items.compactMap { $0.view as? NSButton } ?? []
      guard let button = items.first(where: { $0.accessibilityLabel() == "Keep" }) else {
        fatalError("no Keep in the toolbar")
      }
      return button
    }
    func says(_ step: String, _ values: [String?]) {
      window.layoutIfNeeded()
      let views = [view("save"), view("refresh"), toolbarButton()]
      let busy = values[0] != nil
      let labels = views.map { $0.accessibilityLabel() }
      check(labels == ["Save", "Refresh", "Keep"], "\(step): \(labels)")
      let words = views.map { $0.accessibilityValue() as? String }
      check(words == values, "\(step): \(words)")
      check(view("save").isAccessibilityEnabled() == !busy, "\(step): enabled")
      for view in views {
        guard let spinner = spinner(view) else {
          check(!busy, "\(step): no spinner")
          continue
        }
        check(busy, "\(step): a spinner is left")
        let place = spinner.convert(spinner.bounds, to: view)
        check(view.bounds.contains(place), "\(step): \(place) is outside \(view.bounds)")
      }
    }
    let idle: [String?] = [nil, nil, nil]
    let busy = ["Saving", NSAccessibility.Role.busyIndicator.description(with: nil), "Storing"]
    says("before", idle)
    let height = view("save").frame.height
    check(view("save").accessibilityPerformPress(), "Save takes no press")
    says("busy", busy)
    check(view("save").frame.height == height, "the spinner changed the height")
    check(!view("save").accessibilityPerformPress(), "a disabled button was pressed")
    check(view("refresh").accessibilityPerformPress(), "Refresh takes no press")
    says("the symbols are back", idle)
    check(view("save").accessibilityPerformPress(), "Save takes no press")
    toolbarButton().performClick(nil)
    says("a spinner in the toolbar takes a click", idle)

    guard let rtl = view("rtl").subviews.compactMap({ $0 as? MacButtonFace }).first else {
      fatalError("no native button")
    }
    let (title, symbol) = (
      rtl.cell.titleRect(forBounds: rtl.bounds), rtl.cell.imageRect(forBounds: rtl.bounds)
    )
    check(
      title.minX > rtl.bounds.midX && symbol.minX >= title.maxX,
      "right to left starts at the right, the symbol first: \(symbol) \(title)")

    func hitAbove(_ name: String) -> NSView? {
      let view = view(name)
      let y = view.isFlipped ? -6 : view.bounds.height + 6
      return host.contentHit(at: view.convert(NSPoint(x: 14, y: y), to: nil))
    }
    check(hitAbove("clear") === view("clear"), "the slop of Clear takes no click")
    check(hitAbove("share") !== view("share"), "Share has no slop")
  }
}
