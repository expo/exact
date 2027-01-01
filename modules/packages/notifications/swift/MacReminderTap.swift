import AppKit
import ExactNotifications
import UserNotifications

@MainActor func receiveMacClicks(_ app: ExactMacAppDelegate) {
  UNUserNotificationCenter.current().delegate = app
}

private func reminderClick(_: some NSObject) -> (@MainActor @Sendable (NSObject, Bool) -> Void)? {
  nil
}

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
        if let hidden = keptWindow.window { showMacWindow(hidden) }
      } else if let path {
        if !started {
          startIfNeeded(at: path)
        } else {
          openMacProtocol(self, path)
          if !macosHasMultiWindow, let hidden = keptWindow.window { showMacWindow(hidden) }
        }
      }
    }
  }
}
