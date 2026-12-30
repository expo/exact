import ExactAppModules
import ExactModules
import UserNotifications

extension ExactNotificationsModule {
  func requestNotificationPermission(
    context call: CallContext, args: ExactNotifications_RequestNotificationPermissionArgs
  ) async throws -> NotificationStatus {
    guard call.userActivation, call.foreground else {
      throw ModuleCallError.grantDenied(capability: "userActivation")
    }
    let center = UNUserNotificationCenter.current()
    let before = await center.notificationSettings().authorizationStatus
    guard before == .notDetermined else { return notificationPermission(before) }
    #if os(macOS)
      guard !ProcessInfo.processInfo.arguments.contains("--exact-background") else {
        throw ModuleCallError.permissionDenied(detail: "Allow notifications in a normal run.")
      }
    #endif
    _ = try await center.requestAuthorization(options: [.alert, .sound, .badge])
    return notificationPermission(await center.notificationSettings().authorizationStatus)
  }
}
