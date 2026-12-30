import AppKit

@MainActor func macRouteDividerCursor(_ hit: NSView?) -> NSCursor? {
  isMacRouteDivider(hit) ? .resizeLeftRight : nil
}

@MainActor func isMacRouteDivider(_ view: NSView?) -> Bool {
  view is MacRouteDivider
}

@MainActor
final class AppRouteDividers {
  private var active = [MacRouteDivider]()
  private var saved: [UInt32: CGFloat]?

  // A hidden or compact pane has no divider. Wait for its first visible seam.
  func restore() -> Bool {
    guard saved?.isEmpty == false else { return false }
    var changed = false
    for divider in active {
      guard let width = saved?[divider.route] else { continue }
      let result = divider.restore(width)
      if result >= 0 && width <= divider.limits.upperBound { saved?[divider.route] = nil }
      changed = changed || result > 0
    }
    return changed
  }

  func remember(_ host: SessionView, _ route: UInt32, _ width: CGFloat) {
    saved?[route] = nil
    guard let key = host.splitKey(route) else { return }
    UserDefaults.standard.set(Int(width), forKey: key + ".width")
  }

  func appendStops(to views: inout [NSView], in window: NSWindow) {
    for divider in active where divider.window === window { views.append(divider) }
  }

  func retry() {
    for divider in active { divider.retry() }
    _ = restore()
  }

  func sync(_ host: SessionView, _ snapshot: Snapshot) {
    if saved == nil {
      saved = [:]
      for (route, spec) in macRouteDividers {
        guard let key = host.splitKey(route) else { continue }
        let width = UserDefaults.standard.integer(forKey: key + ".width")
        if width > 0 { saved?[route] = max(spec.1, min(spec.2, CGFloat(width))) }
      }
    }
    var old = active
    let count = active.count
    active = []
    let visible =
      appOpenDialogsCount(host) > 0
      ? []
      : snapshot.entries.filter {
        $0.modal_group == 0 && $0.column < 3 && host.routeRoots.visible.contains($0.node)
      }
    for entry in visible where entry.column < 2 {
      let columns = visible.lazy.filter { $0.outlet == entry.outlet }
      guard let spec = macRouteDividers[entry.route], !entry.paneWidthRequested,
        !snapshot.inert(entry.node),
        let page = host.views[entry.node],
        let next = columns.first(where: { $0.column == entry.column + 1 })
      else { continue }
      let pane = page.convert(page.bounds, to: host)
      let placement = host.placement(entry.outlet, in: snapshot)
      let outlet = placement.parent.convert(placement.frame, to: host)
      // The outlet can lay out its columns in the opposite direction from AppKit.
      let nextPane = host.views[next.node].flatMap {
        $0.superview == nil ? nil : $0.convert($0.bounds, to: host)
      }
      let rtl =
        nextPane.map { $0.midX < pane.midX } ?? (host.userInterfaceLayoutDirection == .rightToLeft)
      let edge = rtl ? pane.minX : pane.maxX
      let bottom = outlet.height > 0 ? outlet.maxY : host.bounds.maxY
      guard pane.width > 0, pane.minY < bottom, edge > outlet.minX, edge < outlet.maxX else {
        continue
      }
      // The inner list can shrink to its minimum when the outer divider moves.
      var other = rtl ? outlet.maxX - pane.maxX : pane.minX - outlet.minX
      if entry.column == 0 && columns.contains(where: { $0.column == 2 }) {
        other += macRouteDividers[next.route]?.1 ?? host.views[next.node]?.frame.width ?? 0
      }
      let limit = MacPaneResize.width(
        proposal: spec.2, total: outlet.width, other: other, min: spec.1, max: spec.2, reserve: 240)
      let divider =
        old.firstIndex { $0.route == entry.route }.map { old.remove(at: $0) } ?? MacRouteDivider()
      active.append(divider)
      divider.route = entry.route
      // An unpainted outlet can be flattened into its parent.
      let last = columns.last { host.views[$0.node]?.superview != nil }
      let anchor = host.views[entry.outlet] ?? last.flatMap { host.views[$0.node] } ?? page
      divider.update(host, anchor, pane, edge, bottom, spec.0, spec.1...limit)
    }
    if !old.isEmpty || active.count != count { host.keyViewLoopDirty = true }
    for divider in old {
      let focused = host.window?.firstResponder === divider
      divider.removeFromSuperview()
      if focused { host.restoreRootResponder() }
    }
  }
}

private final class MacRouteDivider: MacDividers {
  var route: UInt32 = 0
  private var current: CGFloat = 0
  private var initial: CGFloat = 0
  private weak var host: SessionView?
  private var start: CGFloat?
  private var direction: CGFloat = 1
  private(set) var limits: ClosedRange<CGFloat> = 0...0
  private var pending: CGFloat?
  private var restored: CGFloat?

  func update(
    _ host: SessionView, _ anchor: NSView, _ pane: CGRect, _ edge: CGFloat, _ bottom: CGFloat,
    _ width: CGFloat, _ range: ClosedRange<CGFloat>
  ) {
    self.host = host
    initial = width
    current = pane.width
    direction = edge == pane.maxX ? 1 : -1
    limits = range
    // A route can be just one line of text. Its divider spans the column.
    let strip = CGRect(
      x: edge - Self.reach, y: pane.minY, width: 2 * Self.reach,
      height: bottom - pane.minY)
    guard let parent = anchor.superview else { return }
    frame = host.convert(strip, to: parent)
    parent.addSubview(self, positioned: .above, relativeTo: anchor)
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
    if event.clickCount == 2 {
      start = nil
      resize(initial)
    } else if let host {
      start = current - direction * host.convert(event.locationInWindow, from: nil).x
    }
  }

  override func mouseDragged(with event: NSEvent) {
    guard let host, let start else { return }
    resize(start + direction * host.convert(event.locationInWindow, from: nil).x)
  }

  override func keyDown(with event: NSEvent) {
    guard event.modifierFlags.isDisjoint(with: [.command, .control, .option, .shift]) else {
      return super.keyDown(with: event)
    }
    switch event.keyCode {
    case 123: resize(current - 16 * direction)
    case 124: resize(current + 16 * direction)
    default: super.keyDown(with: event)
    }
  }

  override func accessibilityPerformIncrement() -> Bool { resize(current + 16) }
  override func accessibilityPerformDecrement() -> Bool { resize(current - 16) }

  func restore(_ width: CGFloat) -> Int32 {
    guard let session = host?.session else { return 0 }
    let fitted = min(width, limits.upperBound)
    guard fitted != restored else { return 0 }
    let result = fitted == current ? 0 : macSetSplitWidth(session, route, UInt32(fitted))
    if result >= 0 { restored = fitted }
    return result
  }

  @discardableResult private func resize(_ proposal: CGFloat, retrying: Bool = false) -> Bool {
    guard let host, superview != nil, let session = host.session else { return false }
    let width = max(limits.lowerBound, min(limits.upperBound, proposal.rounded()))
    let result = macSetSplitWidth(session, route, UInt32(width))
    pending = result == -2 ? width : nil
    if result >= 0 { host.routeDividers.remember(host, route, width) }
    if result > 0 && !retrying { host.take() }
    return result >= 0
  }
}
