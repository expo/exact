@MainActor final class MacSwipe {
  private var row: SwipeRow?
  private var drag: (start: CGFloat, distance: CGFloat)?

  func reset(_ scroll: SceneScrollView) {
    guard row != nil else { return }
    scroll.flippedDoc.bounds.origin.x = 0
    scroll.setAccessibilityCustomActions(nil)
    row = nil
    drag = nil
  }

  func place(_ scroll: SceneScrollView) {
    guard let scene = scroll.host?.snapshot, let next = SwipeRow(scene, scroll.nodeId) else {
      reset(scroll)
      return
    }
    let doc = scroll.flippedDoc
    let width = scroll.contentView.bounds.width + next.right - next.left
    if doc.frame.width != width { doc.frame.size.width = width }
    if doc.bounds.minX != next.left { doc.bounds.origin.x = next.left }
    if next != row {
      row = next
      drag = nil
      close(scroll)
      scroll.setAccessibilityCustomActions(
        (next.leading + next.trailing).compactMap { button in
          guard button.enabled else { return nil }
          return NSAccessibilityCustomAction(name: scene.name(button.id)) { [weak scroll] in
            guard let scroll, let host = scroll.host, host.views[next.id] === scroll,
              let scene = host.snapshot, SwipeRow(scene, next.id) == next, !scene.inert(next.id)
            else { return false }
            scroll.swipe.close(scroll)
            return host.performAccessiblePress(button.id)
          }
        })
    }
  }

  func wheel(_ scroll: SceneScrollView, _ event: NSEvent) -> Bool {
    guard let row, let host = scroll.host else { return false }
    let x = event.scrollingDeltaX
    if !event.momentumPhase.isEmpty { return abs(x) > abs(event.scrollingDeltaY) }
    let phase = event.phase
    if phase == .began { drag = nil }
    if drag == nil {
      guard phase == .began || phase == .changed || phase.isEmpty,
        abs(x) > abs(event.scrollingDeltaY)
      else { return false }
      drag = (scroll.contentView.scrollPosition.x + row.left, 0)
    }
    guard var current = drag else { return false }
    current.distance -= x
    if phase == .changed || phase == .began {
      drag = current
      let point = min(row.right, max(row.left, current.start + current.distance))
      scroll.moveClip(to: CGPoint(x: point - row.left, y: 0))
      return true
    }
    drag = nil
    guard phase == .ended || phase.isEmpty, scroll.window != nil, host.views[row.id] === scroll,
      let scene = host.snapshot, SwipeRow(scene, row.id) == row, !scene.inert(row.id)
    else {
      close(scroll)
      return true
    }
    let result = row.release(
      from: current.start, travel: current.distance, width: scroll.bounds.width)
    scroll.moveClip(to: CGPoint(x: result.x - row.left, y: 0))
    let click = host.gestureRecognizers.first { $0 is SwipeClick } as? SwipeClick
    if click?.opened !== scroll { click?.dismiss() }
    click?.opened = nil
    if let id = result.press, phase == .ended {
      _ = host.performAccessiblePress(id)
    } else if result.x != row.closed {
      let dismiss = click ?? SwipeClick(target: nil, action: nil)
      if dismiss.view == nil {
        dismiss.delaysPrimaryMouseButtonEvents = false
        dismiss.target = dismiss
        dismiss.action = #selector(dismiss.dismiss)
        host.addGestureRecognizer(dismiss)
      }
      dismiss.opened = scroll
    }
    return true
  }

  func close(_ scroll: SceneScrollView) {
    if let row { scroll.moveClip(to: CGPoint(x: row.closed - row.left, y: 0)) }
  }
}

private final class SwipeClick: NSClickGestureRecognizer {
  weak var opened: SceneScrollView?

  @objc func dismiss() {
    guard let scroll = opened else { return }
    opened = nil
    scroll.swipe.close(scroll)
  }
}
