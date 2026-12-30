extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fatalError("missing window") }
    func find(_ name: String) -> UInt32 { host.testIds.first { $0.value == name }!.key }
    /// The elements an assistive client reaches from the scene, in its order.
    func elements(_ parent: Any) -> [NSView] {
      ((parent as? NSView)?.accessibilityChildren() ?? []).flatMap { child -> [NSView] in
        guard let view = child as? NSView else { return [] }
        return view.isAccessibilityElement() ? [view] + elements(view) : elements(view)
      }
    }
    func item(_ name: String) -> NSView? {
      let found = elements(host).filter { $0.accessibilityLabel() == name }
      precondition(found.count < 2, "\(name) is read \(found.count) times")
      return found.first
    }
    func wait(_ name: String) -> NSView {
      let deadline = Date().addingTimeInterval(8)
      while item(name) == nil {
        if Date() > deadline {
          fatalError("no \(name) in \(elements(host).map { $0.accessibilityLabel() ?? "-" })")
        }
        _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
      return item(name)!
    }
    func press(_ name: String) {
      let revision = host.snapshot!.header.revision
      precondition(host.performAccessiblePress(find(name)), "press \(name)")
      let deadline = Date().addingTimeInterval(8)
      while host.snapshot!.header.revision == revision {
        precondition(Date() < deadline, "no revision after pressing \(name)")
        _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
    }

    let today = wait("Today, 2 tasks, due")
    let tomorrow = wait("Tomorrow, 2 errands, Open")
    precondition(today.accessibilityRole() == .group && tomorrow.accessibilityRole() == .group)
    precondition(item("Open")?.isDescendant(of: tomorrow) == true, "the button left its group")
    precondition(host.views[find("layout")] == nil, "a box without a name got a view")
    let rating = wait("Rated 2 of 3")
    precondition(rating.accessibilityRole() == .image)
    precondition(elements(rating).isEmpty, "the stars are separate stops")
    let star = rating.subviews.first!
    let center = CGPoint(x: star.bounds.midX, y: star.bounds.midY)
    let point = window.convertPoint(toScreen: star.convert(center, to: nil))
    precondition(star.accessibilityHitTest(point) as? NSView === rating)

    host.rebuildKeyViewLoopIfNeeded()
    precondition(host.keyGroups.rank(find("volume"), host.snapshot!) == 0)
    press("mute")
    host.rebuildKeyViewLoopIfNeeded()
    precondition(host.keyGroups.rank(find("volume"), host.snapshot!) == -1)
    precondition(host.keyGroups.rank(find("mute"), host.snapshot!) == 0)

    let signal = wait("Signal")
    precondition(signal.accessibilityRole() == .image && elements(signal).isEmpty)
    host.rebuildKeyViewLoopIfNeeded()
    precondition(host.keyGroups.rank(find("signal"), host.snapshot!) == 0)
    press("toggle")
    precondition(item("Rated 2 of 3") == nil && item("Signal") == nil)
    host.rebuildKeyViewLoopIfNeeded()
    precondition(host.keyGroups.rank(find("toggle"), host.snapshot!) == 0)
    press("toggle")
    precondition(item("Rated 2 of 3") === rating && elements(rating).isEmpty)
    precondition(item("Signal") === signal && elements(signal).isEmpty)

    let status = wait("Online")
    precondition(elements(status).isEmpty)
    press("strip")
    precondition(host.views[find("status")] === status)
    precondition(!status.isAccessibilityElement() && elements(status).isEmpty)
    precondition(item("Today, 2 tasks, due") === today, "the summary went with its background")
    precondition(item("Rated 2 of 3") === rating && rating.accessibilityRole() == .group)
    precondition(elements(rating).count == 3, "the group lost its stars")
    precondition(star.accessibilityHitTest(point) as? NSView === star)

    press("strip")
    precondition(item("Rated 2 of 3") === rating && rating.accessibilityRole() == .image)
    precondition(elements(rating).isEmpty && star.accessibilityHitTest(point) as? NSView === rating)
    precondition(item("Online") === status)

    press("add")
    precondition(wait("Today, 3 tasks, due") === today, "Add replaced the summary")
    precondition(wait("Tomorrow, 3 errands, Open") === tomorrow, "Add replaced the group")
    window.orderOut(nil)
  }
}
