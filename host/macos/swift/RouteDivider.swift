import AppKit

@MainActor func macRouteDividerCursor(_ hit: NSView?) -> NSCursor? {
  hit is MacRouteDivider ? .resizeLeftRight : nil
}

@MainActor
func syncMacRouteDividers(_ host: SessionView, _ snapshot: Snapshot) {
  var old = host.subviews.compactMap { $0 as? MacRouteDivider }
  for entry in snapshot.entries where entry.modal_group == 0 && entry.column < 2 {
    guard let spec = macRouteDividers[entry.route], host.routeRoots.visible.contains(entry.node),
      let page = host.views[entry.node], !snapshot.inert(entry.node),
      snapshot.entries.contains(where: {
        $0.outlet == entry.outlet && $0.column == entry.column + 1 && $0.modal_group == 0
          && host.routeRoots.visible.contains($0.node)
      })
    else { continue }
    let pane = page.convert(page.bounds, to: host)
    let edge = host.userInterfaceLayoutDirection == .rightToLeft ? pane.minX : pane.maxX
    guard pane.width > 0, pane.minY < host.bounds.maxY, edge > 0, edge < host.bounds.width else {
      continue
    }
    let divider =
      old.firstIndex { $0.route == entry.route }.map { old.remove(at: $0) } ?? MacRouteDivider()
    divider.route = entry.route
    divider.update(host, pane, edge, spec)
  }
  for divider in old { divider.removeFromSuperview() }
}

private final class MacRouteDivider: MacDividers {
  var route: UInt32 = 0
  private var current: CGFloat = 0
  private var initial: CGFloat = 0
  private var start: CGFloat = 0
  private var direction: CGFloat = 1
  private var limits: ClosedRange<CGFloat> = 0...0
  private var pending: CGFloat?

  func update(
    _ host: SessionView, _ pane: CGRect, _ edge: CGFloat, _ spec: (CGFloat, CGFloat, CGFloat)
  ) {
    initial = spec.0
    current = pane.width
    direction = edge == pane.maxX ? 1 : -1
    let maxWidth = MacPaneResize.width(
      proposal: spec.2, total: host.bounds.width, other: 0, min: spec.1, max: spec.2, reserve: 240)
    limits = spec.1...maxWidth
    // A route can be just one line of text. Its divider spans the column.
    frame = CGRect(
      x: edge - Self.reach, y: pane.minY, width: 2 * Self.reach,
      height: host.bounds.maxY - pane.minY)
    if host.subviews.last !== self { host.addSubview(self, positioned: .above, relativeTo: nil) }
    setAccessibilityElement(true)
    setAccessibilityRole(.splitter)
    setAccessibilityOrientation(.vertical)
    setAccessibilityMinValue(limits.lowerBound)
    setAccessibilityMaxValue(limits.upperBound)
    setAccessibilityValue(current)
    if let pending { resize(pending, duringApply: true) }
  }

  override var acceptsFirstResponder: Bool { true }

  override func draw(_ dirtyRect: NSRect) {
    NSColor.separatorColor.setFill()
    NSRect(x: Self.reach, y: 0, width: 1, height: bounds.height).fill()
  }

  override func mouseDown(with event: NSEvent) {
    window?.makeFirstResponder(self)
    start = current - direction * event.locationInWindow.x
    if event.clickCount == 2 { resize(initial) }
  }

  override func mouseDragged(with event: NSEvent) {
    resize(start + direction * event.locationInWindow.x)
  }

  override func keyDown(with event: NSEvent) {
    switch event.keyCode {
    case 123: resize(current - 16 * direction)
    case 124: resize(current + 16 * direction)
    default: super.keyDown(with: event)
    }
  }

  override func accessibilityPerformIncrement() -> Bool { resize(current + 16) }
  override func accessibilityPerformDecrement() -> Bool { resize(current - 16) }

  @discardableResult private func resize(_ proposal: CGFloat, duringApply: Bool = false) -> Bool {
    guard let host = superview as? SessionView, let session = host.session else { return false }
    let width = max(limits.lowerBound, min(limits.upperBound, proposal.rounded()))
    let result = macSetSplitWidth(session, route, UInt32(width))
    pending = result == -2 ? width : nil
    if result > 0 && !duringApply { host.take() }
    return result >= 0
  }
}
