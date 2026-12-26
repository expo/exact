extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView, macCoreOffMain == expectsWorker
    else { fatalError("missing window or wrong owner") }
    func view(_ name: String) -> NSView {
      guard
        let view = host.testIds.first(where: { $0.value == name }).flatMap({ host.views[$0.key] })
      else { fatalError("no \(name)") }
      return view
    }
    func until(_ label: String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(8)
      while !ready() {
        if Date() > deadline { fatalError("no \(label)") }
        _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.02))
      }
    }
    window.alphaValue = 0
    window.orderFront(nil)
    until("the boxes") {
      window.displayIfNeeded()
      return host.testIds.values.contains("below")
        && ["panel", "drawer"].allSatisfy { (view($0) as? SceneBoxView)?.fillLayer != nil }
    }
    if NSWorkspace.shared.accessibilityDisplayShouldReduceMotion {
      view("go").accessibilityPerformPress()
      until("the new height") { view("card").bounds.height == 180 }
      precondition(
        ["card", "drawer", "mix", "below"].allSatisfy {
          view($0).layer?.animationKeys()?.contains { $0.hasPrefix("exact.") } != true
        })
      return window.orderOut(nil)
    }

    guard var root = view("card").layer else { fatalError("no layer") }
    while let parent = root.superlayer { root = parent }
    // Core Animation plays the same clocks on layers of its own. They give the expected values.
    let spring = CALayer()
    let ease = CALayer()
    let even = CALayer()
    for layer in [spring, ease, even] { root.addSublayer(layer) }
    root.speed = 0
    root.timeOffset = 100
    CATransaction.flush()
    /// Starts each reference at 0 and lets it run to 1.
    func start() {
      let sprung = CASpringAnimation(keyPath: "position.x")
      (sprung.mass, sprung.stiffness, sprung.damping) = (1, 220, 24)
      sprung.duration = sprung.settlingDuration
      let eased = CABasicAnimation(keyPath: "position.x")
      eased.timingFunction = .init(name: .easeOut)
      let linear = CABasicAnimation(keyPath: "position.x")
      for (layer, clock) in [(spring, sprung), (ease, eased), (even, linear)] {
        if layer !== spring { clock.duration = 0.22 }
        (clock.fromValue, clock.toValue) = (0, 1)
        (clock.beginTime, clock.fillMode) = (root.timeOffset, .both)
        clock.isRemovedOnCompletion = false
        layer.add(clock, forKey: "reference")
      }
    }
    func share(_ layer: CALayer) -> CGFloat { layer.presentation()!.position.x }

    struct Shown {
      var height, angle, scale: CGFloat
      var centre: CGPoint
    }
    func shown(_ name: String) -> Shown {
      let layer = view(name).layer!
      let live = layer.presentation() ?? layer
      let matrix = live.affineTransform()
      let middle = CGPoint(x: live.bounds.width / 2, y: live.bounds.height / 2).applying(matrix)
      return Shown(
        height: live.bounds.height, angle: atan2(matrix.b, matrix.a) * 180 / .pi,
        scale: hypot(matrix.a, matrix.b),
        centre: CGPoint(x: live.position.x + middle.x, y: live.position.y + middle.y))
    }
    let names = ["card", "panel", "drawer", "after", "mix", "below"]
    let rest = Dictionary(uniqueKeysWithValues: names.map { ($0, shown($0)) })
    var wrong: [String] = []
    /// `parts` are the shares of the way that each clock has gone from the first pose.
    func check(_ when: String, spring s: CGFloat, ease e: CGFloat, scale: CGFloat, turn: CGFloat) {
      let below = 80 * e + 40 * e
      let expected: [String: (CGFloat, CGFloat, CGFloat, CGFloat, CGFloat)] = [
        "card": (80 * e, 6 * s, 1, 40 * s, 40 * e),
        "panel": (40 * e, 0, 1, 0, 80 * e + 20 * e),
        "drawer": (40 * e, 0, 1, 0, 20 * e),
        "after": (0, 0, 1, 0, 40 * e),
        "mix": (0, 90 * turn, 1 + 0.5 * scale, 0, below),
        "below": (0, 0, 1, 0, below),
      ]
      for name in names {
        let (first, live, (height, angle, scale, x, y)) = (
          rest[name]!, shown(name), expected[name]!
        )
        let off = [
          live.height - first.height - height, live.angle - angle, (live.scale - scale) * 30,
          live.centre.x - first.centre.x - x, live.centre.y - first.centre.y - y,
        ]
        if off.contains(where: { abs($0) > 0.6 }) {
          wrong.append("\(when) \(name): \(off.map { ($0 * 100).rounded() / 100 })")
        }
      }
    }
    /// The top and the height of a layer on the screen.
    func span(_ layer: CALayer) -> (CGFloat, CGFloat) {
      let live = layer.presentation() ?? layer
      return (live.position.y - live.anchorPoint.y * live.bounds.height, live.bounds.height)
    }
    /// What a rounded box paints is on a layer inside its own, and its shadow stands beside it.
    func paint(_ name: String) -> [(CGFloat, CGFloat)] {
      let box = view(name) as! SceneBoxView
      return [box.fillLayer!].map(span)
        + appOuterShadowCarriers(host, box.nodeId).map { span($0.layer!) }
    }
    let painted = ["panel", "drawer"].map(paint)
    precondition(painted.map(\.count) == [2, 1], "the panel has no shadow")
    func checkPaint(_ when: String, ease e: CGFloat) {
      for (name, first) in zip(["panel", "drawer"], painted) {
        for (part, (before, now)) in zip(first, paint(name)).enumerated() {
          let top = part == 0 ? 0 : 80 * e
          if abs(now.0 - before.0 - top) > 0.6 || abs(now.1 - before.1 - 40 * e) > 0.6 {
            wrong.append("\(when) the paint \(part) of the \(name): \(before) is \(now)")
          }
        }
      }
    }
    func press(_ height: CGFloat) {
      _ = view("go").accessibilityPerformPress()
      until("a height of \(height)") { view("card").bounds.height == height }
      start()
      CATransaction.flush()
    }
    func at(_ time: Double) {
      root.timeOffset = time
      CATransaction.flush()
    }

    press(180)
    check("first frame", spring: 0, ease: 0, scale: 0, turn: 0)
    for time in [0.04, 0.09, 0.15] {
      at(100 + time)
      check(
        "after \(time)", spring: share(spring), ease: share(ease), scale: share(even),
        turn: min(1, share(even) * 2))
      checkPaint("after \(time)", ease: share(ease))
    }
    // A press on the way back starts from what is on the screen.
    let (s, e, t) = (share(spring), share(ease), share(even))
    press(100)
    check("turned back", spring: s, ease: e, scale: t, turn: 1)
    at(100.2)
    check(
      "on the way back", spring: s * (1 - share(spring)), ease: e * (1 - share(ease)),
      scale: t * (1 - share(even)), turn: 1 - share(even) * 2)
    checkPaint("on the way back", ease: e * (1 - share(ease)))
    at(103)
    check("at rest", spring: 0, ease: 0, scale: 0, turn: 0)

    // A drawer that grows alone carries what stands below its parent.
    let closed = ["panel", "below"].map(shown)
    _ = view("open").accessibilityPerformPress()
    until("the open drawer") { view("drawer").bounds.height == 50 }
    start()
    at(root.timeOffset + 0.09)
    let grown = shown("panel").height - closed[0].height - 30 * share(ease)
    let moved = shown("below").centre.y - closed[1].centre.y - 30 * share(ease)
    if abs(grown) > 0.6 || abs(moved) > 0.6 { wrong.append("the open drawer: \(grown) \(moved)") }
    if !wrong.isEmpty { fatalError(wrong.joined(separator: "\n")) }
    window.orderOut(nil)
  }
}
