extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    guard #available(macOS 26, *) else { return }
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fatalError("missing window") }
    func control(_ name: String) -> SceneControlView {
      guard let id = host.testIds.first(where: { $0.value == name })?.key,
        let view = host.views[id] as? SceneControlView
      else { fatalError("missing \(name)") }
      return view
    }
    func surfaces(_ view: NSView) -> [NSGlassEffectView] {
      if let glass = view as? NSGlassEffectView { return [glass] }
      return view.subviews.flatMap(surfaces)
    }
    func frame(_ view: NSView) -> CGRect { view.convert(view.bounds, to: host) }
    let prev = control("prev")
    let next = control("next")
    let more = control("more")
    let buttons = [prev, next, more]
    for mode in 0..<4 {
      window.layoutIfNeeded()
      guard let pair = prev.superview, pair === next.superview,
        surfaces(pair).count == 1, surfaces(more).count == 1, surfaces(host).count == 2,
        surfaces(prev).isEmpty, surfaces(next).isEmpty
      else { fatalError("expected one shared surface and one for More") }
      func gap(_ a: NSView, _ b: NSView) -> CGFloat {
        mode % 2 == 0
          ? frame(b).minX - frame(a).maxX : frame(b).minY - frame(a).maxY
      }
      let spacing: CGFloat = mode < 2 ? 8 : 12
      guard abs(gap(prev, next) - spacing) < 1, abs(gap(next, more) - spacing) < 1,
        buttons.map({ $0.accessibilityLabel() }) == ["Previous", "Next", "More"],
        buttons.allSatisfy({ $0.isAccessibilityElement() && $0.accessibilityRole() == .button }),
        !prev.isAccessibilityEnabled(), !prev.accessibilityPerformPress()
      else { fatalError("layout or disabled action in mode \(mode): \(buttons.map(frame))") }
      for button in [next, prev, more] {
        guard button.isAccessibilityEnabled() else { fatalError("disabled action") }
        let point = button.convert(NSPoint(x: button.bounds.midX, y: button.bounds.midY), to: nil)
        guard host.contentHit(at: point) === button else { fatalError("wrong hit") }
        func mouse(_ type: NSEvent.EventType) -> NSEvent {
          NSEvent.mouseEvent(
            with: type, location: point, modifierFlags: [],
            timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
            context: nil, eventNumber: 1, clickCount: 1, pressure: type == .leftMouseUp ? 0 : 0.5)!
        }
        button.mouseDown(with: mouse(.leftMouseDown))
        guard buttons.filter({ $0.pressed }) == [button] else { fatalError("wrong press") }
        button.mouseUp(with: mouse(.leftMouseUp))
        guard !button.pressed else { fatalError("stuck press") }
        window.layoutIfNeeded()
      }
    }
  }
}
