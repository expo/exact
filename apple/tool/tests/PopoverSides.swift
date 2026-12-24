@MainActor func checkSides(
  _ window: UIWindow, _ host: SessionView, _ anchor: UIButton, _ dialogs: DialogHost,
  _ frames: inout [String], _ check: (Bool, String) -> Void,
  _ require: (String, @MainActor () -> Bool) async -> Bool
) async {
  let bounds = window.bounds
  check(window.traitCollection.horizontalSizeClass == .regular, "expected a regular-width iPad")
  host.semanticContentAttribute = .forceRightToLeft
  host.snapshot?.sizes[2] = (320, 240)
  anchor.bounds.size = CGSize(width: 40, height: 40)
  for side: UInt32 in [4, 3, 1, 2, 0, 4] {
    let edge = !frames.isEmpty && side == 4
    anchor.center = CGPoint(x: edge ? bounds.maxX - 40 : bounds.midX, y: bounds.midY)
    host.snapshot?.dialogs[2]?.side = side
    dialogs.show(2, invoker: 50, animated: false)
    guard let panel = dialogs.controllers[2], let pop = panel.popoverPresentationController,
      await require("presentation", { panel.view.window === window && !dialogs.moving })
    else { return }
    func measure(_ label: String, _ expected: UInt32, width: CGFloat = 320) {
      let p = panel.view.convert(panel.view.bounds, to: window)
      let a = anchor.convert(anchor.bounds, to: window)
      let actual: UInt32 =
        p.minX >= a.maxX
        ? 4
        : p.maxX <= a.minX
          ? 3
          : p.maxY <= a.minY ? 1 : p.minY >= a.maxY ? 2 : 0
      let sample =
        "\(label) \(expected) -> \(actual) panel \(p) anchor \(a) window \(window.bounds)"
      frames.append(sample)
      check(expected == 0 ? pop.permittedArrowDirections == .any : actual == expected, sample)
      check(abs(p.width - width) < 1, "\(label) width \(p.width)")
    }
    measure(edge ? "edge" : "center", edge ? 3 : side)
    if edge {
      anchor.center.x = bounds.midX
      guard await require("moved anchor", { pop.arrowDirection == .left }) else { return }
      measure("moved", 4)
      anchor.center.x += 35
      host.snapshot?.sizes[2] = (390, 240)
      dialogs.refresh(replaced: [], reframed: [2], animated: false)
      guard
        await require(
          "wider content", { pop.arrowDirection == .right && panel.view.bounds.width == 390 })
      else { return }
      measure("wider", 3, width: 390)
      host.snapshot?.sizes[2] = (320, 240)
      dialogs.refresh(replaced: [], reframed: [2], animated: false)
      guard
        await require(
          "restored width", { pop.arrowDirection == .left && panel.view.bounds.width == 320 })
      else { return }
      window.frame.size.width = anchor.frame.maxX + 120
      window.layoutIfNeeded()
      guard await require("narrow window", { pop.arrowDirection == .right }) else { return }
      measure("narrow", 3)
      anchor.center.x = window.bounds.midX
      guard
        await require(
          "neither side fits", { pop.arrowDirection == .up || pop.arrowDirection == .down })
      else { return }
      measure("automatic", 0)
    }
    dialogs.close(2)
    guard await require("dismissal", { panel.presentingViewController == nil && !dialogs.moving })
    else { return }
  }
}
