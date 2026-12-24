import UIKit

class SwipeScroll: SwipeScrollBase {
  private var row: SwipeRow?
  fileprivate var drag: (row: SwipeRow, start: CGFloat, origin: CGFloat)?

  private var seen: (revision: UInt64, tag: Int)?
  override func layoutSubviews() {
    super.layoutSubviews()
    guard let scene = (delegate as? SessionView)?.snapshot else { return }
    guard seen?.revision != scene.header.revision || seen?.tag != tag else { return }
    seen = (scene.header.revision, tag)
    let next = SwipeRow(scene, UInt32(clamping: tag))
    guard row != next else { return }
    let previous = row
    row = next
    if previous?.left != next?.left { contentInset.left = -(next?.left ?? 0) }
    if previous?.content != next?.content || previous?.generation != next?.generation
      || previous?.closed != next?.closed
    {
      contentOffset.x = next?.closed ?? 0
    }
  }

  fileprivate func close() {
    guard let row else { return }
    setContentOffset(CGPoint(x: row.closed, y: contentOffset.y), animated: true)
  }

  override func gestureRecognizerShouldBegin(_ gesture: UIGestureRecognizer) -> Bool {
    guard super.gestureRecognizerShouldBegin(gesture) else { return false }
    if gesture === panGestureRecognizer, let row {
      // UIScrollView can reset the translation mid-drag. Keep the pan origin in the window.
      let pan = panGestureRecognizer
      let origin = pan.location(in: nil).x - pan.translation(in: nil).x
      drag = (row, contentOffset.x, origin)
    }
    return true
  }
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
  let tap = host.gestureRecognizers?.first { $0 is SwipeTap } as? SwipeTap
  if tap?.opened !== scroll { tap?.opened?.close() }
  tap?.opened = nil
  if let id = result.press, let control = host.views[id] as? UIControl {
    host.press(control)
  } else if target != row.closed {
    let dismiss = tap ?? SwipeTap(target: nil, action: nil)
    if dismiss.view == nil {
      dismiss.cancelsTouchesInView = false
      dismiss.addTarget(dismiss, action: #selector(dismiss.dismiss))
      host.addGestureRecognizer(dismiss)
    }
    dismiss.opened = scroll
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
  guard let scene = host.snapshot, let row = SwipeRow(scene, id) else { return nil }
  let elements = read([row.content])
  guard let element = elements.first as? NSObject else { return nil }
  element.accessibilityCustomActions = (row.leading + row.trailing).compactMap { button in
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
  return elements
}
