import Foundation
import ObjectiveC
import UserNotifications

// A timed request can outlive the process and its numeric session identifiers.
private final class ReminderListener: Sendable {
  let key = UUID().uuidString
  let receive: @MainActor @Sendable (Data) -> Void

  init(_ receive: @escaping @MainActor @Sendable (Data) -> Void) {
    self.receive = receive
  }

  static subscript(owner: AnyObject) -> ReminderListener? {
    get {
      objc_getAssociatedObject(owner, unsafeBitCast(Self.self, to: UnsafeRawPointer.self)) as? Self
    }
    set {
      objc_setAssociatedObject(
        owner, unsafeBitCast(Self.self, to: UnsafeRawPointer.self), newValue,
        .OBJC_ASSOCIATION_RETAIN)
    }
  }
}

// The router lock protects the table, including removal from a nonisolated destroy().
private final class ReminderListeners {
  var sessions: [String: ReminderListener] = [:]

  static func of(_ router: ExactNotificationsCenterRouter) -> ReminderListeners {
    let key = unsafeBitCast(Self.self, to: UnsafeRawPointer.self)
    if let listeners = objc_getAssociatedObject(router, key) as? ReminderListeners {
      return listeners
    }
    let listeners = ReminderListeners()
    objc_setAssociatedObject(router, key, listeners, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    return listeners
  }
}

@MainActor public func exactHearReminders(
  _ module: AnyObject, receive: @escaping @MainActor @Sendable (Data) -> Void
) {
  guard module is ExactNotificationsModule, ReminderListener[module] == nil else { return }
  ReminderListener[module] = ReminderListener(receive)
}

@MainActor func startListening(
  _ module: ExactNotificationsModule, _ session: ExactNotificationsSession
) {
  // A launch call can post before the first window adopts the module.
  session.listen { [weak module] bytes in
    if let module { ReminderListener[module]?.receive(bytes) }
  }
}

extension ExactNotificationsSession {
  @MainActor func listen(_ receive: @escaping @MainActor @Sendable (Data) -> Void) {
    let listener = ReminderListener(receive)
    ReminderListener[self] = listener
    router.lock.withLock { ReminderListeners.of(router).sessions[listener.key] = listener }
  }
}

func stopListening(_ session: ExactNotificationsSession) {
  guard let listener = ReminderListener[session] else { return }
  session.router.lock.withLock { ReminderListeners.of(session.router).sessions[listener.key] = nil }
  ReminderListener[session] = nil
}

func markReminder(
  _ session: ExactNotificationsSession, _ content: UNMutableNotificationContent, _ id: String
) {
  guard let listener = ReminderListener[session] else { return }
  content.userInfo["exact.listener"] = listener.key
  content.userInfo["exact.id"] = id
}

func showReminder(
  _ router: ExactNotificationsCenterRouter, _ notification: UNNotification,
  _ options: UNNotificationPresentationOptions
) {
  let request = notification.request
  if let send = router.show(
    request, remote: request.trigger is UNPushNotificationTrigger, options: options)
  {
    Task { @MainActor in send() }
  }
}

extension ExactNotificationsCenterRouter {
  func show(
    _ request: UNNotificationRequest, remote: Bool, options: UNNotificationPresentationOptions
  ) -> (@MainActor @Sendable () -> Void)? {
    guard !remote, !options.intersection([.banner, .list]).isEmpty,
      let key = request.content.userInfo["exact.listener"] as? String,
      let id = request.content.userInfo["exact.id"] as? String
    else { return nil }
    let fields = [
      "id": id, "title": request.content.title, "body": request.content.body,
      "action": "", "reply": "", "data": "{}",
    ]
    guard let bytes = try? JSONEncoder().encode(fields) else { return nil }
    return {
      let listener = self.lock.withLock { ReminderListeners.of(self).sessions[key] }
      listener?.receive(bytes)
    }
  }
}
