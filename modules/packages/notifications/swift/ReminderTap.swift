import UIKit
import UserNotifications

/// A scene connection and a delegate callback can describe the same delivery.
/// A repeating request keeps its identifier but has a new delivery date.
struct ReminderTap {
  let path: String
  let delivery: String

  init?(_ response: UNNotificationResponse?) {
    guard let response, response.actionIdentifier == UNNotificationDefaultActionIdentifier else {
      return nil
    }
    let notification = response.notification
    let request = notification.request
    guard request.identifier.hasPrefix("exact."), !(request.trigger is UNPushNotificationTrigger),
      let path = request.content.userInfo["exact.tapUrl"] as? String,
      path.hasPrefix("/"), !path.hasPrefix("//"), !path.contains("\\")
    else { return nil }
    self.path = path
    delivery = "\(notification.date.timeIntervalSinceReferenceDate):\(request.identifier)"
  }

  @MainActor func take(in scene: UIScene) -> String? {
    var info = scene.session.userInfo ?? [:]
    guard info["exact.reminderDelivery"] as? String != delivery else { return nil }
    info["exact.reminderDelivery"] = delivery
    scene.session.userInfo = info
    return path
  }
}

@MainActor func reminderLocation(_ scene: UIWindowScene, _ options: UIScene.ConnectionOptions)
  -> String?
{
  ReminderTap(options.notificationResponse)?.take(in: scene)
}

extension AppDelegate: UNUserNotificationCenterDelegate {
  nonisolated func userNotificationCenter(
    _ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse,
    withCompletionHandler completion: @escaping @Sendable () -> Void
  ) {
    let tap = ReminderTap(response)
    let target = response.targetScene
    Task { @MainActor in
      defer { completion() }
      let windows = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
      guard let tap,
        let scene = target ?? windows.first(where: { $0.keyWindow != nil })
          ?? (windows.count == 1 ? windows.first : nil),
        let delegate = scene.delegate as? SceneDelegate,
        let screen = delegate.window?.rootViewController as? ScreenController,
        let location = tap.take(in: scene)
      else { return }
      screen.sessions.forEach { $0.syncWindowAuthFence() }
      if screen.sessions.isEmpty {
        screen.restorationActivity = nil
        screen.location = location
      } else {
        screen.open(location)
      }
    }
  }
}
