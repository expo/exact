import UIKit

class SwipeScroll: SwipeScrollBase {
  fileprivate var row: SwipeRow?
  fileprivate var drag: (row: SwipeRow, start: CGFloat, origin: CGFloat)?

  private var seen: (revision: UInt64, tag: Int)?
  override func layoutSubviews() {
    super.layoutSubviews()
    updateRow()
  }

  fileprivate func updateRow() {
    guard let scene = (delegate as? SessionView)?.snapshot else { return }
    guard seen?.revision != scene.header.revision || seen?.tag != tag else { return }
    seen = (scene.header.revision, tag)
    let next = SwipeRow(scene, UInt32(clamping: tag))
    guard row != next else { return }
    let previous = row
    row = next
    let delta = (previous?.left ?? 0) - (next?.left ?? 0)
    if delta != 0 { contentInset.left += delta }
    if previous?.content != next?.content || previous?.generation != next?.generation
      || previous?.id != next?.id || previous?.closed != next?.closed
    {
      clearPresentation()
      contentOffset.x = next?.closed ?? 0
    }
  }

  fileprivate weak var tap: SwipeTap?
  fileprivate var targets: [NSObject] = []

  private func clearPresentation() {
    if tap?.opened === self { tap?.opened = nil }
    for target in targets { target.accessibilityCustomActions = nil }
    targets.removeAll()
    drag = nil
  }

  fileprivate func resetSwipe() {
    clearPresentation()
    seen = nil
    let left = row?.left ?? 0
    row = nil
    if left != 0 { contentInset.left += left }
  }

  fileprivate func close() {
    guard let row else { return }
    setContentOffset(CGPoint(x: row.closed, y: contentOffset.y), animated: true)
  }

  override func gestureRecognizerShouldBegin(_ gesture: UIGestureRecognizer) -> Bool {
    guard super.gestureRecognizerShouldBegin(gesture) else { return false }
    if gesture === panGestureRecognizer {
      updateRow()
      guard let row else { return true }
      // UIScrollView can reset the translation mid-drag. Keep the pan origin in the window.
      let pan = panGestureRecognizer
      let origin = pan.location(in: nil).x - pan.translation(in: nil).x
      drag = (row, contentOffset.x, origin)
    }
    return true
  }
}

@MainActor func resetAuthoredSwipe(_ host: SessionView, _ scroll: UIScrollView) {
  (scroll as? SwipeScroll)?.resetSwipe()
}

@MainActor func finishAuthoredSwipe(
  _ host: SessionView, _ view: UIScrollView, _ target: inout CGFloat
) {
  guard let scroll = view as? SwipeScroll else { return }
  guard let (row, start, origin) = scroll.drag else { return }
  scroll.drag = nil
  target = row.closed
  let pan = scroll.panGestureRecognizer
  guard pan.state == .ended, scroll.window != nil, host.views[row.id] === scroll,
    let scene = host.snapshot, SwipeRow(scene, row.id) == row, !scene.inert(row.id)
  else { return }
  let result = row.release(
    from: start, travel: origin - pan.location(in: nil).x, width: scroll.bounds.width)
  target = result.x
  guard
    let root = sequence(first: scroll as UIView, next: \.superview).first(where: {
      $0 === host || $0.next is UIViewController
    })
  else { return }
  let tap = root.gestureRecognizers?.first { $0 is SwipeTap } as? SwipeTap
  if tap?.opened !== scroll { tap?.opened?.close() }
  tap?.opened = nil
  if let id = result.press, let control = host.views[id] as? UIControl {
    host.press(control)
  } else if target != row.closed {
    let dismiss = tap ?? SwipeTap(target: nil, action: nil)
    if dismiss.view == nil {
      dismiss.cancelsTouchesInView = false
      dismiss.addTarget(dismiss, action: #selector(dismiss.dismiss))
      root.addGestureRecognizer(dismiss)
    }
    dismiss.opened = scroll
    scroll.tap = dismiss
  }
}

private final class SwipeTap: UITapGestureRecognizer {
  weak var opened: SwipeScroll?
  @objc func dismiss() {
    opened?.close()
    opened = nil
  }
}

@MainActor func swipeAccessibility(
  _ host: SessionView, _ id: UInt32, _ read: ([UInt32]) -> [Any]
) -> [Any]? {
  guard let scroll = host.views[id] as? SwipeScroll, let scene = host.snapshot else { return nil }
  scroll.updateRow()
  guard let row = scroll.row else { return nil }
  let elements = read([row.content])
  let actions = (row.leading + row.trailing).compactMap { button -> UIAccessibilityCustomAction? in
    guard button.enabled else { return nil }
    return UIAccessibilityCustomAction(name: scene.name(button.id)) { [weak host] _ in
      guard let host, let current = host.snapshot, SwipeRow(current, id) == row,
        let control = host.views[button.id] as? UIControl
      else { return false }
      (host.views[id] as? SwipeScroll)?.close()
      host.press(control)
      return true
    }
  }
  scroll.targets = elements.compactMap { $0 as? NSObject }
  for target in scroll.targets { target.accessibilityCustomActions = actions }
  return elements
}
