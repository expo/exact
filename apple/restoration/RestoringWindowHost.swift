import UIKit

@MainActor final class RestoringWindowHost: WindowHost {
  let interval = RestorationInterval()
}

@MainActor func suspendRestoration(_ screen: ScreenController?) {
  (screen?.sessions.first?.windowHost as? RestoringWindowHost)?.interval.background()
}

@MainActor func resumeRestoration(_ screen: ScreenController, _ scene: UIScene) {
  guard #available(iOS 27.0, *), let view = screen.sessions.first,
    let host = view.windowHost as? RestoringWindowHost, let session = view.session
  else { return }
  host.interval.enter(
    exact_session_restoration_ticket(session), extend: { scene.extendStateRestoration() },
    complete: { scene.completeStateRestoration() })
}

// A take with no revision follows acknowledgement and placement of all earlier frames.
@MainActor func settleRestoration(_ view: SessionView) {
  guard let host = view.windowHost as? RestoringWindowHost, host.interval.waiting,
    let session = view.session
  else { return }
  host.interval.applied(exact_session_restoration_ticket(session))
}

extension SceneDelegate {
  func sceneDidEnterBackground(_ scene: UIScene) {
    suspendRestoration(window?.rootViewController as? ScreenController)
  }
}
