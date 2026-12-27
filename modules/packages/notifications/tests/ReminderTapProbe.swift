// Runs the tap routing against stand-ins for the UIKit and notification types that a test
// process cannot create. The declarations of this module hide the imported ones.
import ExactModules
import Foundation
import UserNotifications

@MainActor class UIResponder: NSObject {}
final class AppDelegate: UIResponder {}
@MainActor final class SessionView {
  var fences = 0
  func syncWindowAuthFence() { fences += 1 }
}
@MainActor final class ScreenController {
  var sessions: [SessionView] = []
  var restorationActivity: NSUserActivity?
  var location = "exact3:///"
  var opened: [String] = []
  func open(_ location: String) {
    precondition(
      sessions.allSatisfy { $0.fences > opened.count }, "opened before the account check")
    opened.append(location)
  }
}
@MainActor final class UIWindow { var rootViewController: AnyObject? }
@MainActor final class SceneDelegate { var window: UIWindow? }
@MainActor final class UISceneSession { var userInfo: [String: Any]? }
@MainActor class UIScene {
  struct ConnectionOptions { var notificationResponse: UNNotificationResponse? }
  let session = UISceneSession()
  var delegate: AnyObject?
}
final class UIWindowScene: UIScene { var keyWindow: UIWindow? }
@MainActor final class UIApplication {
  static let shared = UIApplication()
  var delegate: AnyObject?
  var connectedScenes: [UIScene] = []
}

final class UNNotificationRequest: NSObject {
  let identifier: String
  let content: UNNotificationContent
  let trigger: NSObject?
  init(identifier: String, content: UNNotificationContent, trigger: NSObject?) {
    (self.identifier, self.content, self.trigger) = (identifier, content, trigger)
  }
}
final class UNPushNotificationTrigger: NSObject {}
final class UNNotification: NSObject {
  let request: UNNotificationRequest
  let date: Date
  init(_ request: UNNotificationRequest, _ date: Date) {
    (self.request, self.date) = (request, date)
  }
}
final class UNNotificationResponse: NSObject {
  let notification: UNNotification
  let actionIdentifier: String
  let targetScene: UIScene?
  init(_ notification: UNNotification, _ action: String, _ scene: UIScene?) {
    (self.notification, actionIdentifier, targetScene) = (notification, action, scene)
  }
}
@objc protocol UNUserNotificationCenterDelegate: NSObjectProtocol {
  @objc optional func userNotificationCenter(
    _ center: UNUserNotificationCenter, willPresent notification: UNNotification,
    withCompletionHandler: @escaping @Sendable (UNNotificationPresentationOptions) -> Void)
  @objc optional func userNotificationCenter(
    _ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse,
    withCompletionHandler: @escaping @Sendable () -> Void)
}
final class UNUserNotificationCenter: NSObject, @unchecked Sendable {
  private static let shared = UNUserNotificationCenter()
  static func current() -> UNUserNotificationCenter { shared }
  weak var delegate: (any UNUserNotificationCenterDelegate)?
  struct Settings { let authorizationStatus: UNAuthorizationStatus }
  nonisolated(unsafe) var status = UNAuthorizationStatus.notDetermined
  nonisolated(unsafe) var prompts = 0
  func notificationSettings() async -> Settings { Settings(authorizationStatus: status) }
  func requestAuthorization(options: UNAuthorizationOptions) async throws -> Bool {
    prompts += 1
    return true
  }
  func add(_ request: UNNotificationRequest) async throws {}
  func removePendingNotificationRequests(withIdentifiers identifiers: [String]) {}
  func removeDeliveredNotifications(withIdentifiers identifiers: [String]) {}
}

final class Taps: @unchecked Sendable {
  private let lock = NSLock()
  private var taps: [ExactNotificationTap] = []
  func add(_ tap: ExactNotificationTap) { lock.withLock { taps.append(tap) } }
  var actions: [String] { lock.withLock { taps.map(\.actionId) } }
}

@main @MainActor struct Probe {
  static let page = "/imports/42?tab=cards#top"

  static func response(
    _ day: Double, id: String = "exact.app.ready", path: String = page,
    action: String = UNNotificationDefaultActionIdentifier, push: Bool = false,
    in scene: UIScene? = nil
  ) -> UNNotificationResponse {
    let content = UNMutableNotificationContent()
    content.userInfo["exact.tapUrl"] = path
    let request = UNNotificationRequest(
      identifier: id, content: content, trigger: push ? UNPushNotificationTrigger() : nil)
    let date = Date(timeIntervalSinceReferenceDate: day * 86_400)
    return UNNotificationResponse(UNNotification(request, date), action, scene)
  }

  /// Returns once the delegate has finished with the response.
  static func deliver(_ response: UNNotificationResponse) async {
    let center = UNUserNotificationCenter.current()
    guard let delegate = center.delegate else { fatalError("no delegate heard the tap") }
    await withCheckedContinuation { done in
      delegate.userNotificationCenter?(center, didReceive: response) { done.resume() }
    }
  }

  static func show(_ screen: ScreenController, in scene: UIWindowScene) {
    let (window, delegate) = (UIWindow(), SceneDelegate())
    window.rootViewController = screen
    delegate.window = window
    scene.delegate = delegate
    if !UIApplication.shared.connectedScenes.contains(where: { $0 === scene }) {
      UIApplication.shared.connectedScenes.append(scene)
    }
  }

  static func main() async {
    let app = AppDelegate()
    UIApplication.shared.delegate = app
    receiveReminderTaps(app)

    // The scene of the tap is known but has no window yet.
    let (scene, screen) = (UIWindowScene(), ScreenController())
    await deliver(response(1, in: scene))
    let nothing = UIScene.ConnectionOptions()
    precondition(reminderLocation(scene, nothing) == page, "a tap before the first window was lost")
    precondition(reminderLocation(UIWindowScene(), nothing) == nil, "two windows took one tap")

    // The connection and the delegate describe one delivery. The page is not open yet.
    let second = UIScene.ConnectionOptions(notificationResponse: response(2))
    precondition(reminderLocation(scene, second) == page, "the connection lost its tap")
    show(screen, in: scene)
    screen.restorationActivity = NSUserActivity(activityType: "page")
    await deliver(response(2))
    precondition(screen.location == "exact3:///", "one delivery opened twice")
    await deliver(response(3))
    precondition(
      screen.location == page && screen.restorationActivity == nil,
      "a tap before the first page was lost")

    let session = SessionView()
    screen.sessions = [session]
    let center = UNUserNotificationCenter.current()
    let refused: [(UNNotificationResponse, String)] = [
      (response(4, action: UNNotificationDismissActionIdentifier), "another action opened a page"),
      (response(4, push: true), "a push opened a page"),
      (response(4, id: "other"), "a foreign notification opened a page"),
      (response(4, path: "https://example.org/x"), "an address opened as a page"),
    ]
    for (response, message) in refused {
      await deliver(response)
      precondition(screen.opened.isEmpty, message)
    }

    // A window installs the router, which hands on only what opens a page.
    let taps = Taps()
    let notifications = ExactNotificationsSession(
      sessionId: 7, generation: 1, allowedSchemes: ["https"], allowedHosts: [],
      onTap: { taps.add($0) })
    precondition(center.delegate !== app)
    let own = notifications.scopedIdentifier(for: "ready")
    await deliver(response(5, id: own, action: "later"))
    await deliver(response(5, id: own, path: "https://example.org/x"))
    precondition(
      taps.actions == ["later", UNNotificationDefaultActionIdentifier], "`onTap` missed a response")
    for (response, message) in refused {
      await deliver(response)
      precondition(screen.opened.isEmpty, message)
    }
    await deliver(response(6))
    await deliver(response(6))
    precondition(screen.opened == [page], "one delivery opened twice")
    await deliver(response(7))
    precondition(screen.opened == [page, page], "a later delivery did not open")
    precondition(taps.actions.count == 2 && session.fences == 2)

    await notifications.destroy().value
    precondition(center.delegate === app, "the last window took the delegate with it")
    print("ok")
  }
}
