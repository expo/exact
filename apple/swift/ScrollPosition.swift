import UIKit

extension ScrollPositionWrites {
  @MainActor func apply(to host: SessionView) {
    for row in writes {
      guard let scroll = host.views[row.node] as? UIScrollView else { continue }
      let inset = scroll.adjustedContentInset
      let range = CGRect(
        x: -inset.left, y: -inset.top,
        width: max(0, scroll.contentSize.width - scroll.bounds.width + inset.left + inset.right),
        height: max(0, scroll.contentSize.height - scroll.bounds.height + inset.top + inset.bottom))
      let target = row.target(from: scroll.contentOffset, in: range)
      let animated = row.smooth && !UIAccessibility.isReduceMotionEnabled
      if target != scroll.contentOffset { scroll.setContentOffset(target, animated: animated) }
      #if SCROLL && VIEWPORT
        host.acceptScrollPosition(
          scroll, id: row.node, axes: row.requestedAxes, destination: animated ? target : nil)
      #endif
    }
  }
}
