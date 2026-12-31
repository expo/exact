extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fatalError("missing window") }
    func control(_ name: String) -> SceneControlView? {
      host.testIds.first { $0.value == name }.flatMap { host.views[$0.key] as? SceneControlView }
    }
    func surfaces(_ view: NSView) -> [NSView] {
      if #available(macOS 26, *) {
        if view is NSGlassEffectView { return [view] }
      } else if view is NSVisualEffectView {
        return [view]
      }
      return view.subviews.flatMap(surfaces)
    }
    func frame(_ view: NSView) -> CGRect { view.convert(view.bounds, to: host) }
    func close(_ a: CGRect, _ b: CGRect) -> Bool {
      abs(a.minX - b.minX) < 1 && abs(a.minY - b.minY) < 1 && abs(a.maxX - b.maxX) < 1
        && abs(a.maxY - b.maxY) < 1
    }
    func wait(_ what: String, _ ready: () -> Bool) {
      let limit = Date(timeIntervalSinceNow: 20)
      while !ready() {
        guard Date() < limit else {
          fatalError("no \(what), surfaces \(surfaces(host).map(frame))")
        }
        RunLoop.main.run(mode: .default, before: Date(timeIntervalSinceNow: 0.05))
      }
    }
    func click(_ name: String) {
      guard let button = control(name) else { fatalError("missing \(name)") }
      let point = button.convert(NSPoint(x: button.bounds.midX, y: button.bounds.midY), to: nil)
      guard host.contentHit(at: point) === button else { fatalError("wrong hit for \(name)") }
      func mouse(_ type: NSEvent.EventType) -> NSEvent {
        NSEvent.mouseEvent(
          with: type, location: point, modifierFlags: [],
          timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
          context: nil, eventNumber: 1, clickCount: 1, pressure: type == .leftMouseUp ? 0 : 0.5)!
      }
      button.mouseDown(with: mouse(.leftMouseDown))
      guard ["prev", "next", "more"].filter({ control($0)?.pressed == true }) == [name]
      else { fatalError("wrong press for \(name)") }
      button.mouseUp(with: mouse(.leftMouseUp))
    }
    var pages: NSView?
    // The button that leads to each state, then whether Previous is enabled and which buttons share
    // one glass.
    let steps: [(String?, Bool, [String])] = [
      (nil, false, ["prev", "next"]), ("next", true, ["prev", "next"]),
      ("prev", false, ["prev", "next"]), ("more", false, ["prev"]),
      ("more", false, ["prev", "next"]), ("more", false, []), ("more", false, ["prev", "next"]),
      ("more", false, ["prev", "next"]),
    ]
    for (at, (press, enabled, pair)) in steps.enumerated() {
      let before = pages.map { frame($0).width }
      if let press { click(press) }
      let next = at != 3
      let row = at == 6 ? ["last"] : ["first", "last"]
      var widths = Set<CGFloat>()
      func lone(_ name: String) -> Bool { control(name).map { surfaces($0).count == 1 } ?? false }
      func members(_ names: [String]) -> [NSView] { names.compactMap(control) }
      func shared(_ names: [String]) -> NSView? {
        let union = members(names).map(frame).reduce(CGRect.null) { $0.union($1) }
        return surfaces(host).first { close(frame($0), union) }
      }
      wait("glass around \(pair) in step \(at)") {
        window.layoutIfNeeded()
        if let pages { widths.insert(frame(pages).width) }
        return control("prev")?.isAccessibilityEnabled() == enabled
          && (control("next") != nil) == next
          && (pair.isEmpty
            ? lone("prev") && lone("next")
            : shared(pair) != nil && members(pair).allSatisfy { surfaces($0).isEmpty })
      }
      if at == 3, let before, let pages {
        let after = frame(pages).width
        guard widths.contains(where: { $0 < before - 1 && $0 > after + 1 }) else {
          fatalError("the glass jumped from \(before) to \(after)")
        }
      }
      wait("glass around \(row) in step \(at)") { shared(row) != nil }
      let last = shared(row)
      guard lone("more"),
        surfaces(host).count == (pair.isEmpty ? 4 : 3) + (control("middle") == nil ? 0 : 1)
      else {
        fatalError("step \(at) shows \(surfaces(host).map(frame))")
      }
      // The first button gives the look, and only an enabled button makes the glass interactive.
      guard let last else { fatalError("missing glass") }
      let radius: CGFloat = at == 6 ? 22 : at == 4 ? 8 : 12
      if #available(macOS 26, *) {
        guard let glass = last as? NSGlassEffectView, glass.style == (at == 6 ? .regular : .clear),
          glass.cornerRadius == radius
        else { fatalError("the first button does not give the look in step \(at)") }
      } else if last.layer?.cornerRadius != radius || last.layer?.masksToBounds != true {
        fatalError("the blur has the wrong corners")
      }
      guard let front = control(row[0]), let siblings = front.superview?.subviews,
        let index = siblings.firstIndex(of: front), index > 0,
        last.isDescendant(of: siblings[index - 1])
      else { fatalError("glass out of order at step \(at)") }
      if (4...6).contains(at) {
        guard let before = control("before"), let pos = siblings.firstIndex(of: before),
          (pos > index) == (at == 5)
        else { fatalError("wrong sibling order at step \(at)") }
      }
      guard ["prev", "next"].compactMap(control).allSatisfy({ $0.face?.cell.isBordered == false })
      else { fatalError("a glass button has a bezel at step \(at)") }
      guard !pair.isEmpty else {
        pages = nil
        continue
      }
      guard let glass = shared(pair), glass !== last, pages == nil || pages === glass else {
        fatalError("the pair got a new glass in step \(at)")
      }
      if #available(macOS 27.0, *) {
        guard (glass as? NSGlassEffectView)?.effectIsInteractive == ![3, 6].contains(at) else {
          fatalError("wrong interaction of the glass in step \(at)")
        }
      }
      pages = glass
      guard
        members(pair + ["more"]).allSatisfy({
          $0.isAccessibilityElement() && $0.accessibilityRole() == .button
        })
      else { fatalError("VoiceOver lost a button in step \(at)") }
    }
    host.teardownForTermination()
    guard pages?.isDescendant(of: host) == false else {
      fatalError("closed session kept its glass")
    }
  }
}
