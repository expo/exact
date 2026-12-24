import AppKit

@MainActor func macRouteDividerCursor(_ hit: NSView?) -> NSCursor? {
  hit is MacRouteDivider ? .resizeLeftRight : nil
}

@MainActor
final class AppRouteDividers {
  private var active = [MacRouteDivider]()

  func appendStops(to views: inout [NSView], in window: NSWindow) {
    for divider in active where divider.window === window { views.append(divider) }
  }

  func retry() {
    for divider in active { divider.retry() }
  }

  func sync(_ host: SessionView, _ snapshot: Snapshot) {
    var old = active
    let count = active.count
    active = []
    let visible = snapshot.entries.filter {
      $0.modal_group == 0 && $0.column < 3 && host.routeRoots.visible.contains($0.node)
    }
    for entry in visible where entry.column < 2 {
      guard let spec = macRouteDividers[entry.route], !snapshot.inert(entry.node),
        let page = host.views[entry.node],
        let next = visible.first(where: {
          $0.outlet == entry.outlet && $0.column == entry.column + 1
        })
      else { continue }
      let pane = page.convert(page.bounds, to: host)
      let placement = host.placement(entry.outlet, in: snapshot)
      let outlet = placement.parent.convert(placement.frame, to: host)
      let rtl = host.userInterfaceLayoutDirection == .rightToLeft
      let edge = rtl ? pane.minX : pane.maxX
      let bottom = outlet.height > 0 ? outlet.maxY : host.bounds.maxY
      guard pane.width > 0, pane.minY < bottom, edge > outlet.minX, edge < outlet.maxX else {
        continue
      }
      // The inner list can shrink to its minimum when the outer divider moves.
      var other = rtl ? outlet.maxX - pane.maxX : pane.minX - outlet.minX
      if entry.column == 0
        && visible.contains(where: { $0.outlet == entry.outlet && $0.column == 2 })
      {
        other += macRouteDividers[next.route]?.1 ?? host.views[next.node]?.frame.width ?? 0
      }
      let limit = MacPaneResize.width(
        proposal: spec.2, total: outlet.width, other: other, min: spec.1, max: spec.2, reserve: 240)
      let divider =
        old.firstIndex { $0.route == entry.route }.map { old.remove(at: $0) } ?? MacRouteDivider()
      active.append(divider)
      divider.route = entry.route
      divider.update(host, pane, edge, bottom, spec.0, spec.1...limit)
    }
    if !old.isEmpty || active.count != count { host.keyViewLoopDirty = true }
    for divider in old { divider.removeFromSuperview() }
  }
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
    _ host: SessionView, _ pane: CGRect, _ edge: CGFloat, _ bottom: CGFloat,
    _ width: CGFloat, _ range: ClosedRange<CGFloat>
  ) {
    initial = width
    current = pane.width
    direction = edge == pane.maxX ? 1 : -1
    limits = range
    // A route can be just one line of text. Its divider spans the column.
    frame = CGRect(
      x: edge - Self.reach, y: pane.minY, width: 2 * Self.reach,
      height: bottom - pane.minY)
    if host.subviews.last !== self { host.addSubview(self, positioned: .above, relativeTo: nil) }
    setAccessibilityElement(true)
    setAccessibilityRole(.splitter)
    setAccessibilityOrientation(.vertical)
    setAccessibilityMinValue(limits.lowerBound)
    setAccessibilityMaxValue(limits.upperBound)
    setAccessibilityValue(current)
  }

  func retry() {
    if let pending { resize(pending, retrying: true) }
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
    case 48:
      if event.modifierFlags.contains(.shift) {
        window?.selectKeyView(preceding: self)
      } else {
        window?.selectKeyView(following: self)
      }
    case 123: resize(current - 16 * direction)
    case 124: resize(current + 16 * direction)
    default: super.keyDown(with: event)
    }
  }

  override func accessibilityPerformIncrement() -> Bool { resize(current + 16) }
  override func accessibilityPerformDecrement() -> Bool { resize(current - 16) }

  @discardableResult private func resize(_ proposal: CGFloat, retrying: Bool = false) -> Bool {
    guard let host = superview as? SessionView, let session = host.session else { return false }
    let width = max(limits.lowerBound, min(limits.upperBound, proposal.rounded()))
    let result = macSetSplitWidth(session, route, UInt32(width))
    pending = result == -2 ? width : nil
    if result > 0 && !retrying { host.take() }
    return result >= 0
  }
}
