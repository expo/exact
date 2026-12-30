import UserNotifications

func notificationPermission(_ status: UNAuthorizationStatus) -> NotificationStatus {
  switch status {
  case .notDetermined: return NotificationStatus(available: true, state: "prompt")
  case .denied: return NotificationStatus(available: true, state: "denied")
  case .authorized, .provisional: return NotificationStatus(available: true, state: "granted")
  #if os(iOS)
    case .ephemeral: return NotificationStatus(available: true, state: "granted")
  #endif
  @unknown default: return NotificationStatus(available: false, state: "denied")
  }
}
