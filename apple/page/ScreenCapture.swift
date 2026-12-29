import UIKit

/// Read the scene before opening the route, then follow this view's traits.
@MainActor func followScreenCapture(_ view: SessionView) {
  if #available(iOS 17.0, *) {
    view.updateTraitsIfNeeded()
    view.registerForTraitChanges([UITraitSceneCaptureState.self]) {
      (view: SessionView, _: UITraitCollection) in
      view.publishCapture()
    }
    view.publishCapture()
  }
}

@available(iOS 17.0, *)
extension SessionView {
  fileprivate func publishCapture() {
    guard let session else { return }
    switch exact_session_screen_captured(session, traitCollection.sceneCaptureState == .active) {
    case 0: break
    case 1: take()
    default: refuse(sessionError())
    }
  }
}
