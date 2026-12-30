import ExactAppModules
import ExactModules
import UserNotifications

extension ExactNotificationsModule {
  func notificationStatus(
    context call: CallContext, args: ExactNotifications_NotificationStatusArgs
  ) async throws -> NotificationStatus {
    notificationPermission(
      await UNUserNotificationCenter.current().notificationSettings().authorizationStatus)
  }
}
