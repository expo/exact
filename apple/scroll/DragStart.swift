import UIKit

// UIKit drives keyboard scrolling through a press recognizer, without a drag delegate call.
// A wheel uses the scroll view's pan, with no touches. Either can bounce at a limit.
class DragInputScroll: DragInputScrollBase {
  fileprivate var origin: ScrollOrigins?
  private var key: ObjectIdentifier?

  override func pressesBegan(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
    if key == nil, !isDragging,
      let press = presses.first(where: { press in
        press.key != nil
          && press.gestureRecognizers?.contains {
            $0.view === self && $0.state == .began
          } == true
      })
    {
      key = ObjectIdentifier(press)
      origin = mainAxis(self).origins
    }
    super.pressesBegan(presses, with: event)
  }

  override func pressesEnded(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
    finishKey(presses, cancelled: false)
    super.pressesEnded(presses, with: event)
  }

  override func pressesCancelled(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
    finishKey(presses, cancelled: true)
    super.pressesCancelled(presses, with: event)
  }

  private func finishKey(_ presses: Set<UIPress>, cancelled: Bool) {
    guard let key, presses.contains(where: { ObjectIdentifier($0) == key }) else { return }
    releaseKey(cancelled)
  }

  fileprivate func releaseKey(_ cancelled: Bool) {
    let started = key != nil && origin == nil
    resetInput()
    guard started, let host = delegate as? SessionView, let id = UInt32(exactly: tag),
      host.views[id] === self
    else { return }
    scrollDragEndHook(host, self, id, cancelled, false)
  }

  fileprivate func resetInput() {
    key = nil
    origin = nil
  }
}

@MainActor func resetDragInput(_ scroll: UIScrollView) {
  (scroll as? DragInputScroll)?.resetInput()
}

@MainActor func scrollDragStartHook(_ view: SessionView, _ id: UInt32) {
  guard let scroll = view.views[id] as? DragInputScroll else { return }
  scroll.releaseKey(true)
  guard view.views[id] === scroll else { return }
  let pan = scroll.panGestureRecognizer
  if pan.numberOfTouches == 0 && (pan.state == .began || pan.state == .changed) {
    scroll.origin = mainAxis(scroll).origins
    return
  }
  postDragStart(view, id, scroll)
}

@MainActor func indirectScrollMoved(
  _ view: SessionView, _ id: UInt32, _ scroll: UIScrollView, animating: @autoclosure () -> Bool
) -> Bool {
  guard let port = scroll as? DragInputScroll, let origin = port.origin,
    view.views[id] === port
  else { return true }
  let now = mainAxis(port)
  guard now.valid else { return true }
  if view.reports.applying || animating() {
    port.origin = now.origins
    return true
  }
  let position = now.origins.position
  guard position != origin.position, position != mainAxis(port, at: origin.raw).origins.position
  else { return true }
  port.origin = nil
  let generation = view.snapshot?.node(id)?.generation
  func current() -> Bool {
    view.views[id] === port && view.snapshot?.node(id)?.generation == generation
  }
  if view.reports.pending[id]?.completed == true {
    view.flushReports(finishedOnly: true)
    guard current() else { return false }
  }
  postDragStart(view, id, port)
  return current()
}

@MainActor private func postDragStart(_ view: SessionView, _ id: UInt32, _ scroll: UIScrollView) {
  guard let snapshot = view.snapshot,
    let row: ExactSceneScrollExtent = snapshot.row(id, .scrollextent),
    row.scroll_events & 1 != 0, let target = snapshot.nativeTarget(id)
  else { return }
  // Posting the start can synchronously replace the scroller.
  setScrollDrag(scroll, id, target.target.generation)
  if !view.nativeInput(target, .scrolldragstart) { setScrollDrag(scroll, id, nil) }
}

private func setScrollDrag(_: some UIView, _: UInt32, _: UInt32?) {}
private func scrollDragEndHook(_: some UIView, _: UIScrollView, _: UInt32, _: Bool, _: Bool) {}
