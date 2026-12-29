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
    guard let raw = view.session, openWindowless(view, raw) else {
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
  // Only the first open can hydrate kept answers, even if the file appears later.
  objc_setAssociatedObject(view, adoptionKey, true, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  view.frame = frame
  if view.viewport != frame.size, let raw = view.session {
    let size = frame.size
    if exact_session_resize(raw, Float(size.width), Float(size.height), view.font) {
      view.viewport = size
    }
  }
  view.setNeedsLayout()
  return view
}

private func openWindowless<T>(_: T, _ raw: UnsafeMutableRawPointer) -> Bool {
  let root: StaticString = "/"
  return exact_session_open(raw, root.utf8Start, root.utf8CodeUnitCount)
}

private var adoptionKey: UnsafeRawPointer {
  unsafeBitCast(AppDelegate.self, to: UnsafeRawPointer.self)
}

func openedWithoutWindow(_ view: SessionView) -> Bool {
  objc_getAssociatedObject(view, adoptionKey) != nil
}
