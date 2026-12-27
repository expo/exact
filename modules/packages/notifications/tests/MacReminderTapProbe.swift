// Runs the tap routing of a Mac app against stand-ins for the host and the notification types that a
// test process cannot create. The declarations of this module hide the imported ones.
import AppKit
import ExactModules
import UserNotifications

@MainActor struct KeptWindow { var window: NSWindow? }
@MainActor final class ExactMacAppDelegate: NSObject, NSApplicationDelegate {
  var keptWindow = KeptWindow()
  var opened: [String] = []
}
@MainActor func openMacProtocol(_ app: ExactMacAppDelegate, _ route: String) {
  app.opened.append(route)
}
@MainActor func showMacWindow(_ window: NSWindow) {}

@main @MainActor struct Probe {
  static func deliver(_ path: String, action: String, to center: UNUserNotificationCenter) async {
    let content = UNMutableNotificationContent()
    content.userInfo["exact.tapUrl"] = path
    let request = UNNotificationRequest(
      identifier: exactAppReminder("tea"), content: content, trigger: nil)
    let response = UNNotificationResponse(UNNotification(request, Date()), action, nil)
    await withCheckedContinuation { done in
      center.delegate?.userNotificationCenter?(center, didReceive: response) { done.resume() }
    }
  }

  static func main() async {
    let app = ExactMacAppDelegate()
    NSApplication.shared.delegate = app
    let center = UNUserNotificationCenter.current()
    let session = ExactNotificationsSession(
      sessionId: 7, generation: 1, allowedSchemes: ["https"], allowedHosts: [], onTap: { _ in })
    await deliver("/timers/1", action: UNNotificationDismissActionIdentifier, to: center)
    precondition(app.opened.isEmpty, "a dismissal opened a page")
    await deliver("/timers/1", action: UNNotificationDefaultActionIdentifier, to: center)
    precondition(app.opened == ["/timers/1"], "the tap opened no page")
    await session.destroy().value
    print("ok")
  }
}
