import UIKit

extension AppDelegate {
  func application(
    _ application: UIApplication, didRegisterForRemoteNotificationsWithDeviceToken token: Data
  ) {
    registration(application, .success(token))
  }

  func application(
    _ application: UIApplication, didFailToRegisterForRemoteNotificationsWithError error: Error
  ) {
    registration(application, .failure(error))
  }

  private func registration(_ application: UIApplication, _ result: Result<Data, Error>) {
    for scene in application.connectedScenes {
      guard let window = (scene.delegate as? SceneDelegate)?.window,
        let screen = window.rootViewController as? ScreenController
      else { continue }
      for view in screen.sessions where view.session != nil {
        let host = AppModuleHost.owned(by: view)
        deliverPushRegistration(host.module, result, exactPushEnvironment)
      }
    }
  }
}
