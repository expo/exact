func snapshotSnapPortRow(_ snapshot: Snapshot, _ id: UInt32) -> ExactSceneSnapPort? {
  snapshot.row(id, .snapport)
}

/// A trackpad swipe over a snapping scroller. AppKit passes at most one event of a swipe to the view
/// and then moves the clip itself, so the swipe is read from the movement of the clip.
struct MacSnapSwipe {
  /// Fingers that have not moved for this long rest.
  private static let rest: TimeInterval = 0.2
  private var start = CGPoint.zero
  private var origin = CGPoint.zero
  private var last: (offset: CGPoint, time: TimeInterval)?
  /// The last movement that was fast enough for a flick.
  private var quick: (speed: CGPoint, offset: CGPoint, time: TimeInterval)?

  init() {}

  @MainActor init(_ scroll: SceneScrollView) {
    start = scroll.contentView.scrollPosition
    // A swipe during a turn counts from the stop to which the scroller turns.
    origin = scroll.lineWheel?.target ?? start
    last = (start, CACurrentMediaTime())
  }

  mutating func move(to offset: CGPoint) {
    let time = CACurrentMediaTime()
    // Frames can arrive together after a stall.
    guard let last, offset != last.offset, time - last.time >= 0.03 else { return }
    let passed = time - last.time
    if passed >= Self.rest { quick = nil }
    let speed = CGPoint(
      x: (offset.x - last.offset.x) / passed, y: (offset.y - last.offset.y) / passed)
    if max(abs(speed.x), abs(speed.y)) > 250 { quick = (speed, offset, time) }
    self.last = (offset, time)
  }

  /// The side to which a swipe that has ended flicks on each axis, or 0, and the offset it counts
  /// from. After a quick release AppKit slows the clip down for about 0.2 seconds and ends the
  /// swipe 0.1 seconds later. When the fingers rest, it ends the swipe as they lift.
  func flick(_ port: ExactSceneSnapPort) -> (side: CGPoint, origin: CGPoint)? {
    guard let last, let quick, last.time - quick.time >= 0.12,
      CACurrentMediaTime() - last.time < Self.rest
    else { return nil }
    var origin = origin
    let side = SnapAreas.flick(
      port, speed: quick.speed, from: start, to: quick.offset, origin: &origin)
    return (side, origin)
  }
}

/// The offsets that a scroller can rest at, and the part of its clip that nothing covers.
@MainActor private func snapBox(_ scroll: SceneScrollView) -> (range: CGRect, visible: CGRect) {
  let clip = scroll.contentView
  let inset = clip.contentInsets
  let credit = scroll.documentCredit
  // AppKit measures positions from the resting clip origin. Include the
  // clearance paid by padding or removed by negative content margins.
  let visible = CGRect(
    x: credit.left, y: credit.top,
    width: max(0, clip.bounds.width - inset.left - inset.right - credit.left - credit.right),
    height: max(0, clip.bounds.height - inset.top - inset.bottom - credit.top - credit.bottom))
  return (CGRect(origin: .zero, size: clip.scrollRange.size), visible)
}

@MainActor func snapMacScrollTarget(
  _ host: SessionView, _ id: UInt32, _ scrollView: NSView, _ proposed: CGPoint
) -> CGPoint {
  guard let scroll = scrollView as? SceneScrollView, let snapshot = host.snapshot,
    let port = snapshotSnapPortRow(snapshot, id)
  else { return proposed }
  let (range, visible) = snapBox(scroll)
  let nearest = snapshot.snapAreas.target(id, port, proposed, range: range, visible: visible)
  guard let (side, origin) = scroll.snapSwipe.flick(port), side != .zero else { return nearest }
  // AppKit has coasted freely, also past stops where a flick must stop. Only a flick that would
  // return turns to the next stop.
  let next = snapshot.snapAreas.target(
    id, port, proposed, range: range, visible: visible, dragOrigin: origin, flick: side)
  func turns(_ side: CGFloat, _ nearest: CGFloat, _ origin: CGFloat) -> Bool {
    side != 0 && side * (nearest - origin) <= 0.5
  }
  return CGPoint(
    x: turns(side.x, nearest.x, origin.x) ? next.x : nearest.x,
    y: turns(side.y, nearest.y, origin.y) ? next.y : nearest.y)
}

/// Turns to the stop of the gesture that ends. Returns the time until it arrives, or nil at rest.
@MainActor func glideToStop(_ scroll: SceneScrollView) -> Double? {
  // The rows of a list settle first.
  guard let host = scroll.host, scroll.snapAxis != 0, scroll.placement == nil else { return nil }
  let now = scroll.contentView.scrollPosition
  let stop = snapMacScrollTarget(host, scroll.nodeId, scroll, now)
  guard max(abs(stop.x - now.x), abs(stop.y - now.y)) > scroll.contentView.scrollPixel / 2
  else { return nil }
  scroll.snapSwipe = MacSnapSwipe()
  let wheel = MacLineWheel(scroll)
  scroll.lineWheel = wheel
  return wheel.glide(to: stop)
}

@MainActor func snapRest(_ host: SessionView, _ snapshot: Snapshot, _ id: UInt32) -> SnapRest? {
  guard let scroll = host.views[id] as? SceneScrollView, !scroll.isLiveScrolling else { return nil }
  let (range, visible) = snapBox(scroll)
  return SnapRest(
    at: scroll.contentView.scrollPosition, range: range, visible: visible,
    placesRows: scroll.placement != nil)
}

@MainActor func moveSnap(_ host: SessionView, _ id: UInt32, to offset: CGPoint) {
  guard let scroll = host.views[id] as? SceneScrollView else { return }
  let range = scroll.contentView.scrollRange
  scroll.followContent(to: CGPoint(x: range.minX + offset.x, y: range.minY + offset.y))
}
