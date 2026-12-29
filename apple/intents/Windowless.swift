import UIKit

extension AppDelegate {
  private var pendingKey: UnsafeRawPointer {
    unsafeBitCast(SessionView.self, to: UnsafeRawPointer.self)
  }

  fileprivate(set) var pendingSession: SessionView? {
    get { objc_getAssociatedObject(self, pendingKey) as? SessionView }
    set {
      objc_setAssociatedObject(self, pendingKey, newValue, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    }
  }

  func windowlessSession() -> SessionView? {
    if let pendingSession { return pendingSession }
    // Leave the first publication for the window. No display link runs before adoption.
    let view = SessionView(
      frame: UIScreen.main.bounds, identity: allocateSessionId(), openAtCreation: false,
      exactApp: sharedExactApp())
    let root: StaticString = "/"
    guard let raw = view.session, exact_session_open(raw, root.utf8Start, root.utf8CodeUnitCount)
    else {
      view.dispose()
      return nil
    }
    pendingSession = view
    return view
  }
}

@MainActor func adoptPendingSession(_ app: AppDelegate?, _ frame: CGRect) -> SessionView? {
  guard let app, let view = app.pendingSession else { return nil }
  app.pendingSession = nil
  view.frame = frame
  view.setNeedsLayout()
  return view
}
