import UIKit

func exact_session_departure(_: UnsafeMutableRawPointer) -> UInt64 { 1 }
func exact_session_answer_departure(_: UnsafeMutableRawPointer, _: UInt64, _: Bool) -> Bool { true }

final class SessionView: UIView {
  var session: UnsafeMutableRawPointer? { Unmanaged.passUnretained(self).toOpaque() }
  func sessionError() -> String { "" }
  func refuse(_ message: String) { fatalError(message) }
  func take() { syncDeparture(self) }
}

// A dismissal can outlive its coordinator. Another take must not mistake a
// failed presentation for an alert the person can answer.
final class Cover: UIViewController {
  weak var host: SessionView?
  override var transitionCoordinator: UIViewControllerTransitionCoordinator? { nil }

  override func viewWillDisappear(_ animated: Bool) {
    super.viewWillDisappear(animated)
    precondition(isBeingDismissed)
    host?.take()
  }
}

@main final class AppDelegate: UIResponder, UIApplicationDelegate {}

final class SceneDelegate: UIResponder, UIWindowSceneDelegate {
  var window: UIWindow?

  func scene(
    _ scene: UIScene, willConnectTo session: UISceneSession, options: UIScene.ConnectionOptions
  ) {
    let window = UIWindow(windowScene: scene as! UIWindowScene)
    self.window = window
    let owner = UIViewController()
    let host = SessionView(frame: window.bounds)
    owner.view = host
    window.rootViewController = owner
    window.makeKeyAndVisible()
    DispatchQueue.main.async {
      let cover = Cover()
      cover.host = host
      owner.present(cover, animated: false) {
        cover.dismiss(animated: false) {
          Task { @MainActor in
            let deadline = Date().addingTimeInterval(3)
            while !(owner.presentedViewController is UIAlertController) && Date() < deadline {
              try? await Task.sleep(nanoseconds: 50_000_000)
            }
            let shown = owner.presentedViewController is UIAlertController
            let result = ["failures": shown ? [] : ["missing departure prompt"]]
            let file = URL.documentsDirectory.appending(path: "modal-sheet-bounds.json")
            try! JSONSerialization.data(withJSONObject: result).write(to: file, options: .atomic)
          }
        }
      }
    }
  }
}
