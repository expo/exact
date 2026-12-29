import AppKit
import ExactNotifications
import UserNotifications

private func reminderClick(_: some NSObject) -> (@MainActor @Sendable (NSObject, Bool) -> Void)? {
  nil
}

/// The reminder router, which the first window installs, hands this delegate each tap that opens
/// a page.
extension ExactMacAppDelegate: UNUserNotificationCenterDelegate {
  nonisolated func userNotificationCenter(
    _ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse,
    withCompletionHandler completion: @escaping @Sendable () -> Void
  ) {
    let path = response.exactReminderPath
    let click = reminderClick(response)
    Task { @MainActor in
      defer { completion() }
      if let click {
        click(self, false)
        return
      }
      guard let path else { return }
      openMacProtocol(self, path)
      if let hidden = keptWindow.window { showMacWindow(hidden) }
    }
  }
}
