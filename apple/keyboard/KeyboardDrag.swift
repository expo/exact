import UIKit

// A scroller with an interactive dismissal mode moves the docked keyboard with the finger.
// UIKit places the keyboard guide before it calls this target, and when the finger lifts it
// reports the frame, duration and curve of the rest of the way to KeyboardHost.
@MainActor func followKeyboardDrag(_ scroll: UIScrollView) {
  let (pan, action) = (scroll.panGestureRecognizer, #selector(KeyboardHost.dragged(_:)))
  pan.removeTarget(KeyboardHost.self, action: action)
  let modes: [UIScrollView.KeyboardDismissMode] = [.interactive, .interactiveWithAccessory]
  if modes.contains(scroll.keyboardDismissMode) {
    pan.addTarget(KeyboardHost.self, action: action)
  }
}

extension KeyboardHost {
  @objc fileprivate static func dragged(_ pan: UIPanGestureRecognizer) {
    guard pan.state == .changed, let scroll = pan.view as? UIScrollView,
      let screen = scroll.window?.rootViewController as? ScreenController
    else { return }
    attached(to: screen)?.followFinger(on: scroll)
  }

  private func followFinger(on scroll: UIScrollView) {
    guard let controller, let root = controller.viewIfLoaded, let reported = observedFrame
    else { return }
    let previous = heldFrame
    heldFrame = nil
    let rest = resolve(reported, in: root)
    let guide = root.keyboardLayoutGuide.layoutFrame
    let docked = rest.frame.intersection(root.bounds)
    // An undocking keyboard narrows its guide before UIKit reports a frame.
    if rest.docked, guide.minY > docked.minY, abs(guide.minX - docked.minX) <= 1,
      abs(guide.maxX - docked.maxX) <= 1, !slidesSheet(of: scroll)
    {
      heldFrame = CGRect(
        x: guide.minX, y: guide.minY, width: guide.width, height: root.bounds.maxY - guide.minY)
    }
    guard heldFrame != previous else { return }
    draggedList = scroll
    let minY = openKeyboardMinY(in: root)
    if minY != laidOutMinY {
      prepareResize(to: minY)
      root.setNeedsLayout()
      fitPage(controller)
    }
    keyboardGuideMoved(controller)
  }

  // From the top of its list, a drag slides the sheet down whole. The sheet moves further than
  // the keyboard and takes the field with it. UIKit resizes a sheet between two detents instead.
  private func slidesSheet(of scroll: UIScrollView) -> Bool {
    let owner = sequence(first: scroll as UIResponder, next: \.next).lazy
      .compactMap { $0 as? UIViewController }.first
    guard
      let sheet = owner?.presentingViewController?.presentedViewController?.presentationController,
      let page = sheet.presentedView
    else { return false }
    let rest = sheet.frameOfPresentedViewInContainerView
    return page.frame.minY > rest.minY + 1 && page.frame.height >= rest.height - 1
  }
}
