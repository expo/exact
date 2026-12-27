import UIKit

extension SessionView {
  // Resolve relative movement against UIKit's live offset, including any
  // earlier commands in this batch. Insets extend the reachable range.
  private func scrollElement(_ batch: ArraySlice<(UInt32, UInt32)>) {
    guard batch.count == 3, let (tag, id) = batch.first, tag == 54,
      let (xTag, x) = batch.dropFirst().first, xTag == 55, let (yTag, y) = batch.last, yTag == 56,
      let snapshot, let target = snapshot.node(id), target.flags & SceneFlag.scrolls != 0,
      !snapshot.inert(id), let scroll = views[id] as? UIScrollView, !scroll.isHidden,
      scroll.window != nil
    else { return }
    let dx = CGFloat(Float(bitPattern: x))
    let dy = CGFloat(Float(bitPattern: y))
    guard dx.isFinite, dy.isFinite else { return }
    moveScroll(scroll, id: id) { current, _, _ in
      (current.x + dx, current.y + dy)
    }
  }

  // An outer scroll view needs the inner destination even during an animation.
  @discardableResult private func moveScroll(
    _ scroll: UIScrollView, id: UInt32, kind: UInt32 = 0,
    requireOverflow: Bool = false,
    measure: ((UInt32, CGPoint) -> Void)? = nil,
    aim: @escaping () -> CGPoint? = { nil },
    target: (CGPoint, CGSize, UIEdgeInsets) -> (CGFloat?, CGFloat?)
  ) -> CGPoint {
    let current = scroll.contentOffset
    let port = scroll.bounds.size
    let inset = scroll.adjustedContentInset
    let (x, y) = target(current, port, inset)
    let size = scroll.contentSize
    func clamp(_ point: CGPoint) -> CGPoint {
      CGPoint(
        x: max(-inset.left, min(point.x, size.width + inset.right - port.width)),
        y: max(-inset.top, min(point.y, size.height + inset.bottom - port.height)))
    }
    var next = clamp(CGPoint(x: x ?? current.x, y: y ?? current.y))
    // Nearest leaves an already visible axis alone, even during a bounce.
    if x == nil || (requireOverflow && size.width <= port.width) { next.x = current.x }
    if y == nil || (requireOverflow && size.height <= port.height) { next.y = current.y }
    if let measure {
      measure(id, next)
      return next
    }
    guard next != current else { return current }
    if kind >= 32 { endRevealTravel(scroll) }
    let place = scroll.contentOffset
    let animated = kind >= 32 && !UIAccessibility.isReduceMotionEnabled
    if animated && kind & 3 == 2 && retargetEnd(scroll, next) { return next }
    if kind >= 32 && followTarget(scroll, aim) { return next }
    scroll.setContentOffset(next, animated: animated)
    if !animated {
      joinResize(scroll, from: place, end: kind & 3 == 2)
      acceptScrollMovement(scroll, id: id, from: current, clamp: clamp)
    }
    return next
  }

  // A reveal that answers a resize lands a turn after it. While that resize still animates the
  // port, the content travels with the edge instead of arriving first. What the reveal moves
  // beyond the edge lands at once.
  private func joinResize(_ scroll: UIScrollView, from: CGPoint, end: Bool) {
    let layer = scroll.layer
    let pending = EndResize.take(scroll)
    let resize = layer.animationKeys()?.lazy
      .compactMap { layer.animation(forKey: $0) as? CABasicAnimation }
      .last { $0.keyPath == "bounds.size" && $0.isAdditive && $0.fromValue as? CGSize != .zero }
    guard let edge = resize?.fromValue as? CGSize, let shown = layer.presentation()?.bounds.size,
      let travel = resize?.copy() as? CABasicAnimation
    else {
      if end { pending?.join(scroll, from: from, owner: self) }
      return
    }
    let key = revealTravel
    let earlier = (layer.animation(forKey: key) as? CABasicAnimation)?.fromValue as? CGPoint
    // The copy is as far along as the resize, so its start is the distance over the part of the
    // resize still to come.
    func begin(_ earlier: CGFloat?, _ distance: CGFloat, _ edge: CGFloat, _ left: CGFloat)
      -> CGFloat
    {
      guard left * edge > 0 else { return 0 }
      return max(min(0, -edge), min((earlier ?? 0) + distance * edge / left, max(0, -edge)))
    }
    let to = scroll.contentOffset
    let port = scroll.bounds.size
    let start = CGPoint(
      x: begin(earlier?.x, from.x - to.x, edge.width, shown.width - port.width),
      y: begin(earlier?.y, from.y - to.y, edge.height, shown.height - port.height))
    guard start != .zero else { return layer.removeAnimation(forKey: key) }
    showRevealTravel(scroll, travel, from: start, owner: self)
  }

  // Hosts link only the viewport, list and animation hooks their commands use.
  @inline(__always) private func acceptScrollMovement<T>(
    _ scroll: T, id: UInt32, from: CGPoint, clamp: (CGPoint) -> CGPoint
  ) {}

  @inline(__always) private func restoreRowOffset<T>(_ scroll: T, _ rect: CGRect, _ kind: UInt32) {}

  private func retargetEnd(_: some UIScrollView, _: CGPoint) -> Bool { false }
  private func followTarget(_: some UIScrollView, _: () -> CGPoint?) -> Bool { false }

  // Insets precede their reveal in the acknowledged batch. Looking up the scene
  // parents also supports a target that UIKit paints without a separate view.
  // With `measure` nothing moves. It hears where each scroll view would go, also behind a dialog
  // that has opened since.
  func revealElement(
    _ batch: ArraySlice<(UInt32, UInt32)>, measure: ((UInt32, CGPoint) -> Void)? = nil
  ) {
    if batch.last?.0 == 56 { return scrollElement(batch) }
    guard let (kind, id) = batch.last, let snapshot, let target = snapshot.node(id),
      measure != nil || !snapshot.inert(id)
    else { return }
    let generation = target.generation
    var owner: UInt32 = 0
    var edges: [UInt32: UIEdgeInsets] = [:]
    for (tag, bits) in batch.dropLast() {
      let value = CGFloat(Int32(bitPattern: bits)) / 64
      switch tag {
      case 48: owner = bits
      case 49: edges[owner, default: .zero].top = value
      case 50: edges[owner, default: .zero].right = value
      case 51: edges[owner, default: .zero].bottom = value
      case 52: edges[owner, default: .zero].left = value
      default: return
      }
    }
    var rect = target.frame
    if let margin = edges[id] {
      rect.origin.x -= margin.left
      rect.origin.y -= margin.top
      rect.size.width = max(0, rect.width + margin.left + margin.right)
      rect.size.height = max(0, rect.height + margin.top + margin.bottom)
    }

    var placed = false
    var parent = snapshot.parent(id)
    while let key = UInt32(exactly: parent) {
      guard self.snapshot === snapshot, let ancestor = snapshot.node(key) else { return }
      if ancestor.flags & SceneFlag.scrolls != 0 {
        guard let scroll = views[key] as? UIScrollView, !scroll.isHidden,
          scroll.window != nil
        else { return }
        if kind >= Float.leastNormalMagnitude.bitPattern {
          return restoreRowOffset(scroll, rect, kind)
        }
        let padding = edges[key] ?? .zero
        let border = scrollBorder(scroll)
        let local = rect.offsetBy(dx: -border, dy: -border)
        // Padding can pay part of a safe edge. It obscures the row but does
        // not increase the scroll view's native content range.
        let credit = reorderCredit(self, key)
        let aim = { [weak self] in
          var aim: CGPoint?
          if self?.snapshot?.node(id)?.generation == generation {
            self?.revealElement(batch) { if $0 == key { aim = $1 } }
          }
          return aim
        }
        // The inner list can use its insets to clear a bar. A page that fits around
        // it must not move by its own safe area to align the same row again.
        let requireOverflow = placed || !scroll.isScrollEnabled || !scroll.isUserInteractionEnabled
        let next = moveScroll(
          scroll, id: key, kind: kind, requireOverflow: requireOverflow, measure: measure, aim: aim
        ) {
          current, port, inset in
          let (left, top) = (inset.left + credit.left, inset.top + credit.top)
          let x = revealOffset(
            current.x, max(0, port.width - left - inset.right - credit.right), after: left,
            padding.left, padding.right, local.minX, local.maxX, (kind >> 2) & 3)
          let y = revealOffset(
            current.y, max(0, port.height - top - inset.bottom - credit.bottom), after: top,
            padding.top, padding.bottom, local.minY, local.maxY, kind & 3)
          return (x, y)
        }
        placed = true
        rect = rect.offsetBy(dx: -next.x, dy: -next.y)
      }
      rect = rect.offsetBy(dx: CGFloat(ancestor.x), dy: CGFloat(ancestor.y))
      parent = snapshot.parent(key)
    }
  }
}

private let revealTravel = "exact-reveal"

@MainActor private func showRevealTravel(
  _ scroll: UIScrollView, _ travel: CABasicAnimation, from start: CGPoint, owner: UIView?
) {
  travel.keyPath = "bounds.origin"
  travel.fromValue = start
  travel.toValue = CGPoint.zero
  travel.delegate = nil
  travel.isRemovedOnCompletion = true
  scroll.layer.add(travel, forKey: revealTravel)
  // A drag and a scroll to the top end the travel.
  if scroll.delegate == nil { scroll.delegate = owner as? any UIScrollViewDelegate }
}

// UIKit clamps a growing port in the frame setter. A shrinking port can stay at its old
// offset until the app answers the resize. Only that second case needs a pending distance.
@MainActor private final class EndResize {
  private static let key = unsafeBitCast(EndResize.self, to: UnsafeRawPointer.self)
  private static let duration = 0.25
  private let expires = CACurrentMediaTime() + duration
  private let distance: CGFloat

  init(_ scroll: UIScrollView, distance: CGFloat) {
    self.distance = distance
    objc_setAssociatedObject(scroll, Self.key, self, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  }

  @discardableResult static func take(_ scroll: UIScrollView) -> EndResize? {
    guard let pending = objc_getAssociatedObject(scroll, key) as? EndResize else { return nil }
    objc_setAssociatedObject(scroll, key, nil, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    return pending
  }

  func join(_ scroll: UIScrollView, from: CGPoint, owner: SessionView) {
    let delta = scroll.contentOffset.y - from.y
    guard CACurrentMediaTime() < expires, delta > 0, delta <= distance + 1,
      !scroll.isTracking, !scroll.isDragging, !scroll.isDecelerating,
      !UIAccessibility.isReduceMotionEnabled
    else { return }
    Self.ease(scroll, from: from, owner: owner)
  }

  static func ease(_ scroll: UIScrollView, from: CGPoint, owner: SessionView?) {
    let layer = scroll.layer
    let to = scroll.contentOffset
    guard from.x == to.x, from.y != to.y else { return }
    let shown =
      layer.animation(forKey: revealTravel) == nil
      ? from.y : layer.presentation()?.bounds.origin.y ?? from.y
    let travel = CABasicAnimation()
    travel.isAdditive = true
    travel.duration = duration
    travel.timingFunction = CAMediaTimingFunction(name: .easeInEaseOut)
    showRevealTravel(scroll, travel, from: CGPoint(x: 0, y: shown - to.y), owner: owner)
  }
}

@MainActor func prepareEndResize(
  _ scroll: UIScrollView, _ frame: CGRect, _ stationary: @autoclosure () -> Bool
) -> ((SessionView?) -> Void)? {
  let old = scroll.frame
  guard old.size != frame.size else { return nil }
  EndResize.take(scroll)
  guard old.width == frame.width, old.minY == frame.minY, scroll.window != nil,
    !scroll.isHidden, stationary(), UIView.inheritedAnimationDuration == 0,
    !UIAccessibility.isReduceMotionEnabled
  else { return nil }
  let from = scroll.contentOffset
  let inset = scroll.adjustedContentInset
  let end = scroll.contentSize.height + inset.bottom - scroll.bounds.height
  guard end > -inset.top, abs(from.y - end) <= 1 else { return nil }
  return { owner in
    if old.height > frame.height && scroll.contentOffset == from {
      _ = EndResize(scroll, distance: old.height - frame.height)
    } else {
      EndResize.ease(scroll, from: from, owner: owner)
    }
  }
}

/// Ends the travel of a reveal with the content where the screen shows it.
@MainActor func endRevealTravel(_ scroll: UIScrollView) {
  EndResize.take(scroll)
  let layer = scroll.layer
  guard layer.animation(forKey: revealTravel) != nil else { return }
  let shown = layer.presentation()?.bounds.origin
  layer.removeAnimation(forKey: revealTravel)
  guard let shown else { return }
  let inset = scroll.adjustedContentInset
  let size = scroll.contentSize
  let port = scroll.bounds.size
  // The caller can run inside an animation of UIKit's.
  UIView.performWithoutAnimation {
    scroll.contentOffset = CGPoint(
      x: max(-inset.left, min(shown.x, size.width + inset.right - port.width)),
      y: max(-inset.top, min(shown.y, size.height + inset.bottom - port.height)))
  }
}

private func scrollBorder<T>(_: T?) -> CGFloat { 0 }
