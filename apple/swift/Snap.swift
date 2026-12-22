import UIKit

class SnapScroll: SnapScrollBase {
  var snapDragOrigin: CGPoint?
  var snapSettle: (release: CGPoint, target: CGPoint)?

  #if !os(tvOS)
    // A coasting pager can claim the touch before the list knows its direction.
    @objc(gestureRecognizer:shouldRecognizeSimultaneouslyWithGestureRecognizer:)
    func sharesPagePan(_ gesture: UIGestureRecognizer, _ other: UIGestureRecognizer) -> Bool {
      guard gesture === panGestureRecognizer, let pager = other.view as? SnapScroll,
        other === pager.panGestureRecognizer, pager.isPagingEnabled, pager.isDecelerating,
        maximumZoomScale == 1, isDescendant(of: pager)
      else { return false }
      let port = bounds.inset(by: adjustedContentInset).size
      return contentSize.width <= port.width + 0.5 && contentSize.height > port.height
    }
  #endif
}

#if !REPORTS
  extension SessionView: UIScrollViewDelegate {
    func scrollViewWillBeginDragging(_ scroll: UIScrollView) {
      beginSnapDrag(self, scroll)
    }
  }
#endif

@MainActor func beginSnapDrag(_ host: SessionView, _ scroll: UIScrollView) {
  guard let view = scroll as? SnapScroll else { return }
  var origin = scroll.contentOffset
  if view.isDecelerating, let (release, target) = view.snapSettle {
    // Count an interrupted stop once, only on axes still travelling toward it.
    func resume(_ start: CGFloat, _ now: CGFloat, _ end: CGFloat) -> CGFloat {
      (start < now && now < end) || (end < now && now < start) ? end : now
    }
    origin.x = resume(release.x, origin.x, target.x)
    origin.y = resume(release.y, origin.y, target.y)
  }
  view.snapSettle = nil
  view.snapDragOrigin = origin
  #if !os(tvOS)
    let id = UInt32(clamping: scroll.tag)
    let inset = scroll.adjustedContentInset
    var pages = false
    if let scene = host.snapshot, let port: ExactSceneSnapPort = scene.row(id, .snapport),
      inset.left == 0, inset.right == 0, scroll.maximumZoomScale == 1,
      scroll.contentSize.height + inset.top + inset.bottom <= scroll.bounds.height + 0.5
    {
      let credit = reorderCredit(host, id)
      pages =
        credit.left == 0 && credit.right == 0
        && scene.snapAreas.pagesByWidth(
          id, port, width: scroll.bounds.width, content: scroll.contentSize.width)
    }
    if pages != scroll.isPagingEnabled { scroll.isPagingEnabled = pages }
  #endif
}

extension SessionView {
  @objc func scrollViewWillEndDragging(
    _ scroll: UIScrollView, withVelocity velocity: CGPoint,
    targetContentOffset target: UnsafeMutablePointer<CGPoint>
  ) {
    let view = scroll as? SnapScroll
    defer { view?.snapDragOrigin = nil }
    let id = UInt32(clamping: scroll.tag)
    guard let s = snapshot, let port: ExactSceneSnapPort = s.row(id, .snapport) else {
      return
    }
    defer { finishDeleteSwipe(self, scroll, &target.pointee.x) }
    // UIKit projects from the interrupted destination. A second clamp
    // from the fractional drag origin would consume the previous page twice.
    #if !os(tvOS)
      guard !scroll.isPagingEnabled else { return }
    #endif
    let box = CGRect(origin: .zero, size: scroll.bounds.size).inset(by: scroll.adjustedContentInset)
    let range = CGRect(
      x: -box.origin.x, y: -box.origin.y,
      width: max(0, scroll.contentSize.width - box.size.width),
      height: max(0, scroll.contentSize.height - box.size.height))
    let visible = box.inset(by: reorderCredit(self, id))
    target.pointee = s.snapAreas.target(
      id, port, target.pointee, range: range, visible: visible, dragOrigin: view?.snapDragOrigin)
    if view?.snapDragOrigin != nil {
      view?.snapSettle = (scroll.contentOffset, target.pointee)
    }
  }
}

private func finishDeleteSwipe(_: some UIView, _: UIScrollView, _: inout CGFloat) {}
