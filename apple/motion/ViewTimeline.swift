import UIKit

// Resolve the untransformed box once per layout. A keyframe can move the
// subject without moving the endpoints of its own timeline.
@MainActor struct ViewTimeline {
  let source: UInt32
  private let horizontal: Bool
  private let reversed: Bool
  private let start, length: CGFloat
  private let credit: UIEdgeInsets

  private let inset: MotionViewSource?

  init?(
    _ consumer: UInt32, _ id: UInt32, _ named: MotionViewSource?, _ session: SessionView,
    _ snapshot: Snapshot
  ) {
    guard named != nil || consumer == MotionWire.viewX || consumer == MotionWire.viewY,
      let box = snapshot.node(id)
    else { return nil }
    inset = named
    horizontal = named?.horizontal ?? (consumer == MotionWire.viewX)
    length = CGFloat(horizontal ? box.width : box.height)
    var origin = CGFloat(horizontal ? box.x : box.y)
    var parent = snapshot.parent(id)
    while let node = UInt32(exactly: parent) {
      if let scroll = session.views[node] as? UIScrollView, !(scroll is UITextView) {
        source = node
        start = origin - scrollBorder(scroll)
        reversed = horizontal && scrollsLeft(session, node)
        credit = reorderCredit(session, node)
        return
      }
      guard let ancestor = snapshot.node(node) else { return nil }
      origin += CGFloat(horizontal ? ancestor.x : ancestor.y)
      parent = snapshot.parent(node)
    }
    return nil
  }

  func progress(_ visible: CGRect, _ content: CGSize, _ timeline: MotionTimeline) -> Double? {
    let port = visible.inset(by: credit)
    let size = horizontal ? port.width : port.height
    let extent = horizontal ? content.width - visible.width : content.height - visible.height
    guard extent > 0, size > 0 else { return nil }
    let offset = horizontal ? visible.minX : visible.minY
    let leadingCredit = horizontal ? credit.left : credit.top
    let distance = min(max(offset, 0), extent) + leadingCredit + size - start
    var at = reversed ? size + length - distance : distance
    var span = size + length
    if let inset {
      let leading = CGFloat(inset.start) * (inset.percentMask & 1 == 0 ? 1 : size / 100)
      let trailing = CGFloat(inset.end) * (inset.percentMask & 2 == 0 ? 1 : size / 100)
      at -= trailing
      span -= leading + trailing
    }
    guard span > 0 else { return nil }
    let inner = min(length, span - length)
    func edge(_ code: UInt8, _ value: Float, _ percent: Bool) -> CGFloat {
      let bounds: (CGFloat, CGFloat)
      switch code {
      case MotionViewRange.contain: bounds = (inner, span - inner)
      case MotionViewRange.entry: bounds = (0, inner)
      case MotionViewRange.exit: bounds = (span - inner, span)
      case MotionViewRange.entry_crossing: bounds = (0, length)
      case MotionViewRange.exit_crossing: bounds = (span - length, span)
      default: bounds = (0, span)  // cover
      }
      return bounds.0 + CGFloat(value) * (percent ? (bounds.1 - bounds.0) / 100 : 1)
    }
    let mask = timeline.percentMask
    let a = edge(mask >> 2 & 7, timeline.start, mask & 1 != 0)
    let b = edge(mask >> 5, timeline.end, mask & 2 != 0)
    return b > a ? Double((at - a) / (b - a)) : (at < a ? -1 : 1)
  }
}

private func scrollBorder<T>(_: T?) -> CGFloat { 0 }
