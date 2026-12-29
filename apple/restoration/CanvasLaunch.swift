import UIKit

// Layout can precede attachment. Leave the activity with the controller so UIKit
// can still save it while the Canvas view waits for its display.
@MainActor private final class CanvasLaunch {
  static let key = UnsafeRawPointer(
    Unmanaged.passUnretained(CanvasLaunch.self as AnyObject).toOpaque())
  weak var screen: ScreenController?
  let launch: (ScreenController, SessionView) -> Void

  init(_ screen: ScreenController, _ launch: @escaping (ScreenController, SessionView) -> Void) {
    self.screen = screen
    self.launch = launch
  }
}

@MainActor func launchWhenMounted(
  _ screen: ScreenController, _ view: SessionView,
  _ launch: @escaping (ScreenController, SessionView) -> Void
) {
  if view.session != nil { return launch(screen, view) }
  objc_setAssociatedObject(
    view, CanvasLaunch.key, CanvasLaunch(screen, launch), .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
}

@MainActor func resumeCanvasLaunch(_ view: SessionView) {
  guard let pending = objc_getAssociatedObject(view, CanvasLaunch.key) as? CanvasLaunch else {
    return
  }
  objc_setAssociatedObject(view, CanvasLaunch.key, nil, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  if let screen = pending.screen { pending.launch(screen, view) }
}
