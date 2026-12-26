// ExactNotifications: iOS Swift 6 local reminders & tap-to-URL adapter for
// `@exact/notifications` (`local` Beta slice, LLP 1209.003 D1/D2, LLP 1172.008 E2/E9).
// Session-scoped (zero process-wide mutable state, P12); one cooperative forwarding delegate
// per notification center chains to the app's prior delegate (never replaces
// UIApplication.delegate).

import ExactModules
import Foundation
import UserNotifications

/// The start of the identifier of every request that this package adds.
private let exactReminderPrefix = "exact."

/// The identifier of a reminder that belongs to the app. The first part of a session's
/// identifiers is a number, so the two never meet.
func exactAppReminder(_ id: String) -> String { "\(exactReminderPrefix)app.\(id)" }

/// When the system shows a reminder. A reminder with a time belongs to the app, so it stays
/// when the session that scheduled it ends.
public enum ExactReminderTime: Sendable, Equatable {
  case at(Date)
  case daily(hour: Int, minute: Int)

  /// Reads the options `at` and `daily` of a call. Without either, the reminder has no time.
  init?(at: Double?, daily: String?) throws {
    switch (at, daily) {
    case (nil, nil): return nil
    case (let at?, nil):
      // The range of a JavaScript Date.
      guard abs(at) <= 8.64e15 else {
        throw ModuleCallError.invalidArgument(field: "at", detail: "at must be epoch milliseconds")
      }
      self = .at(Date(timeIntervalSince1970: at / 1000))
    case (nil, let daily?):
      let parts = daily.split(separator: ":", omittingEmptySubsequences: false)
      let digits = UInt8(ascii: "0")...UInt8(ascii: "9")
      guard parts.count == 2,
        parts.allSatisfy({ $0.utf8.count == 2 && $0.utf8.allSatisfy(digits.contains) }),
        let hour = UInt8(parts[0]), hour < 24, let minute = UInt8(parts[1]), minute < 60
      else {
        throw ModuleCallError.invalidArgument(
          field: "daily", detail: "daily must be a time from 00:00 to 23:59")
      }
      self = .daily(hour: Int(hour), minute: Int(minute))
    case (_?, _?):
      throw ModuleCallError.invalidArgument(field: "daily", detail: "pass at or daily, not both")
    }
  }

  /// Nil shows the reminder at once, as for a time in the past.
  func trigger(now: Date = Date()) -> UNNotificationTrigger? {
    switch self {
    case .at(let date):
      let wait = date.timeIntervalSince(now)
      if wait <= 0 { return nil }
      // A calendar trigger counts whole seconds, and one in the past never fires.
      if wait < 60 { return UNTimeIntervalNotificationTrigger(timeInterval: wait, repeats: false) }
      var calendar = Calendar(identifier: .gregorian)
      calendar.timeZone = .gmt
      var parts = calendar.dateComponents(
        [.year, .month, .day, .hour, .minute, .second],
        from: Date(timeIntervalSince1970: date.timeIntervalSince1970.rounded(.up)))
      (parts.calendar, parts.timeZone) = (calendar, calendar.timeZone)
      return UNCalendarNotificationTrigger(dateMatching: parts, repeats: false)
    case .daily(let hour, let minute):
      // Without a time zone, the parts follow the clock of the device.
      return UNCalendarNotificationTrigger(
        dateMatching: DateComponents(hour: hour, minute: minute), repeats: true)
    }
  }
}

public struct ExactLocalReminder: Sendable, Equatable {
  public let id: String
  public let title: String
  public let body: String
  public let time: ExactReminderTime?
  public let tapUrl: String?

  public init(
    id: String,
    title: String,
    body: String,
    time: ExactReminderTime? = nil,
    tapUrl: String? = nil
  ) {
    self.id = id
    self.title = title
    self.body = body
    self.time = time
    self.tapUrl = tapUrl
  }
}

public struct ExactNotificationTap: Sendable, Equatable {
  public let notificationId: String
  public let actionId: String
  public let tapUrl: String?

  public init(notificationId: String, actionId: String, tapUrl: String?) {
    self.notificationId = notificationId
    self.actionId = actionId
    self.tapUrl = tapUrl
  }
}

/// Validates tap-to-URL payloads against session-scoped scheme and host allowlists.
/// Matches the Rust `validate_tap_url` rules: raw characters are checked before parsing,
/// and credentials, dangerous schemes, foreign hosts and traversal are refused.
public func exactValidateNotificationTapUrl(
  _ raw: String,
  allowedSchemes: Set<String>,
  allowedHosts: Set<String>
) throws -> URL {
  let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
  guard !trimmed.isEmpty, trimmed.utf8.count <= 2048 else {
    throw ModuleCallError.invalidArgument(
      field: "tapUrl",
      detail: "tap URL must be 1..=2048 bytes"
    )
  }
  let hasForbiddenByte = trimmed.utf8.contains { byte in
    byte < 0x20 || byte == 0x7f || byte == UInt8(ascii: "\\") || byte == UInt8(ascii: " ")
  }
  if hasForbiddenByte || trimmed.unicodeScalars.contains(where: { $0.properties.isWhitespace }) {
    throw ModuleCallError.invalidArgument(
      field: "tapUrl",
      detail: "tap URL contains whitespace, backslashes, or control characters"
    )
  }
  if let sepRange = trimmed.range(of: "://") {
    let afterScheme = trimmed[sepRange.upperBound...]
    if let pathStart = afterScheme.firstIndex(where: { $0 == "/" || $0 == "?" || $0 == "#" }),
      afterScheme[pathStart] == "/"
    {
      let pathTail = afterScheme[pathStart...]
      let rawPath =
        pathTail.split(whereSeparator: { $0 == "?" || $0 == "#" }).first.map(String.init) ?? ""
      if exactHasDotSegmentTraversal(rawPath) {
        throw ModuleCallError.invalidArgument(
          field: "tapUrl",
          detail: "tap URL path must not contain traversal segments"
        )
      }
    }
  }
  let parsed: URL?
  if #available(iOS 17, macOS 14, *) {
    parsed = URL(string: trimmed, encodingInvalidCharacters: false)
  } else {
    parsed = URL(string: trimmed)
  }
  guard let url = parsed, url.absoluteString == trimmed,
    let scheme = url.scheme?.lowercased()
  else {
    throw ModuleCallError.invalidArgument(
      field: "tapUrl",
      detail: "tap URL must be a well-formed URI with an explicit scheme"
    )
  }
  if ["javascript", "data", "file", "vbscript"].contains(scheme) {
    throw ModuleCallError.invalidArgument(
      field: "tapUrl",
      detail: "forbidden tap URL scheme \(scheme)"
    )
  }
  guard allowedSchemes.contains(scheme) else {
    throw ModuleCallError.invalidArgument(
      field: "tapUrl",
      detail: "scheme \(scheme) is not in the session allowlist"
    )
  }
  if url.user != nil || url.password != nil {
    throw ModuleCallError.invalidArgument(
      field: "tapUrl",
      detail: "tap URL authority must be a bare host without credentials"
    )
  }
  guard let host = url.host?.lowercased(), !host.isEmpty else {
    throw ModuleCallError.invalidArgument(
      field: "tapUrl",
      detail: "tap URL must include a non-empty host"
    )
  }
  if !allowedHosts.isEmpty, !allowedHosts.contains(host) {
    throw ModuleCallError.invalidArgument(
      field: "tapUrl",
      detail: "host \(host) is outside the session allowlist"
    )
  }
  if url.pathComponents.contains("..") || url.pathComponents.contains(".")
    || exactHasDotSegmentTraversal(url.path)
  {
    throw ModuleCallError.invalidArgument(
      field: "tapUrl",
      detail: "tap URL path must not contain traversal segments"
    )
  }
  return url
}

private func exactHasDotSegmentTraversal(_ path: String) -> Bool {
  for rawSeg in path.split(separator: "/", omittingEmptySubsequences: false) {
    let seg = String(rawSeg)
    if seg == "." || seg == ".." {
      return true
    }
    guard let decoded = seg.removingPercentEncoding else {
      return true
    }
    if decoded == "." || decoded == ".." || decoded.contains("/") || decoded.contains("\\") {
      return true
    }
  }
  return false
}

/// The notification center calls a session and its router make.
public protocol ExactNotificationCenter: AnyObject, Sendable {
  var delegate: (any UNUserNotificationCenterDelegate)? { get set }
  func requestAuthorization(options: UNAuthorizationOptions) async throws -> Bool
  func add(_ request: UNNotificationRequest) async throws
  func removePendingNotificationRequests(withIdentifiers identifiers: [String])
  func removeDeliveredNotifications(withIdentifiers identifiers: [String])
}

extension UNUserNotificationCenter: ExactNotificationCenter {}

extension ExactNotificationCenter {
  /// Removes the requests that wait and the notifications on screen.
  func withdraw(_ identifiers: [String]) {
    removePendingNotificationRequests(withIdentifiers: identifiers)
    removeDeliveredNotifications(withIdentifiers: identifiers)
  }
}

/// Per-session route: answers only for requests prefixed for one `(sessionId, generation)`.
public final class ExactNotificationsDelegateProxy: @unchecked Sendable {
  private let lock = NSLock()
  let prefix: String
  private let allowedSchemes: Set<String>
  private let allowedHosts: Set<String>
  private var onTap: (@Sendable (ExactNotificationTap) -> Void)?

  public init(
    sessionId: UInt64,
    generation: UInt64,
    allowedSchemes: Set<String>,
    allowedHosts: Set<String>,
    onTap: @escaping @Sendable (ExactNotificationTap) -> Void
  ) {
    self.prefix = "\(exactReminderPrefix)\(sessionId).\(generation)."
    self.allowedSchemes = Set(allowedSchemes.map { $0.lowercased() })
    self.allowedHosts = Set(allowedHosts.map { $0.lowercased() })
    self.onTap = onTap
  }

  public func detach() {
    lock.withLock { onTap = nil }
  }

  func handle(identifier fullId: String, actionId: String, rawUrl: String?) {
    let localId = String(fullId.dropFirst(prefix.count))
    let validatedUrl = rawUrl.flatMap {
      try? exactValidateNotificationTapUrl(
        $0,
        allowedSchemes: allowedSchemes,
        allowedHosts: allowedHosts
      ).absoluteString
    }
    let handler = lock.withLock { onTap }
    handler?(
      ExactNotificationTap(notificationId: localId, actionId: actionId, tapUrl: validatedUrl)
    )
  }
}

/// Cooperative forwarding delegate, one per notification center. It shows this package's
/// reminders while the app is in front, where the system shows nothing without a delegate. A tap
/// goes to the session whose prefix the identifier carries; everything else goes to the
/// delegate the app installed before. The prior delegate is restored when the last
/// member leaves.
///
/// Finding the installed router, changing its members and installing or restoring
/// the center's delegate all run on the main actor, so two sessions joining or leaving at once
/// see one router and one prior delegate. The lock guards only the routes the delegate
/// callbacks read from the center's own queue.
public final class ExactNotificationsCenterRouter: NSObject, UNUserNotificationCenterDelegate,
  @unchecked Sendable
{
  private let lock = NSLock()
  private weak var prior: UNUserNotificationCenterDelegate?
  private var routes: [String: ExactNotificationsDelegateProxy] = [:]
  /// The windows and sessions that joined.
  @MainActor private var members = 0

  private init(prior: UNUserNotificationCenterDelegate?) {
    self.prior = prior
    super.init()
  }

  /// Joins the center's router, installing one that chains to the current delegate. The member
  /// receives taps through `proxy`.
  @MainActor
  static func attach(
    _ proxy: ExactNotificationsDelegateProxy? = nil, to center: any ExactNotificationCenter
  )
    -> ExactNotificationsCenterRouter
  {
    let router =
      (center.delegate as? ExactNotificationsCenterRouter)
      ?? ExactNotificationsCenterRouter(prior: center.delegate)
    router.members += 1
    if let proxy { router.lock.withLock { router.routes[proxy.prefix] = proxy } }
    center.delegate = router
    return router
  }

  /// Leaves the router; the last member out restores the prior delegate.
  @MainActor
  func detach(
    _ proxy: ExactNotificationsDelegateProxy? = nil, from center: any ExactNotificationCenter
  ) {
    members -= 1
    if let proxy { lock.withLock { _ = routes.removeValue(forKey: proxy.prefix) } }
    if members == 0, center.delegate === self {
      center.delegate = prior
    }
  }

  private func route(for identifier: String) -> ExactNotificationsDelegateProxy? {
    lock.withLock { routes.first { identifier.hasPrefix($0.key) }?.value }
  }

  /// Hands a response to the session whose prefix `identifier` carries; false when none does.
  func deliverTap(identifier: String, actionId: String, userInfo: [AnyHashable: Any]) -> Bool {
    guard let proxy = route(for: identifier) else { return false }
    proxy.handle(
      identifier: identifier,
      actionId: actionId,
      rawUrl: userInfo["exact.tapUrl"] as? String
    )
    return true
  }

  /// How a notification shows while the app is in front. Nil when this package did not add it.
  func presentation(of identifier: String) -> UNNotificationPresentationOptions? {
    identifier.hasPrefix(exactReminderPrefix) ? [.banner, .list, .sound] : nil
  }

  public func userNotificationCenter(
    _ center: UNUserNotificationCenter,
    willPresent notification: UNNotification,
    withCompletionHandler completionHandler:
      @escaping @Sendable (UNNotificationPresentationOptions) -> Void
  ) {
    if let shown = presentation(of: notification.request.identifier) {
      completionHandler(shown)
    } else if let prior,
      prior.responds(
        to: #selector(Self.userNotificationCenter(_:willPresent:withCompletionHandler:)))
    {
      prior.userNotificationCenter?(
        center,
        willPresent: notification,
        withCompletionHandler: completionHandler
      )
    } else {
      completionHandler([])
    }
  }

  public func userNotificationCenter(
    _ center: UNUserNotificationCenter,
    didReceive response: UNNotificationResponse,
    withCompletionHandler completionHandler: @escaping @Sendable () -> Void
  ) {
    let request = response.notification.request
    if deliverTap(
      identifier: request.identifier,
      actionId: response.actionIdentifier,
      userInfo: request.content.userInfo
    ) || request.identifier.hasPrefix(exactReminderPrefix) {
      completionHandler()
    } else if let prior,
      prior.responds(
        to: #selector(Self.userNotificationCenter(_:didReceive:withCompletionHandler:)))
    {
      prior.userNotificationCenter?(
        center,
        didReceive: response,
        withCompletionHandler: completionHandler
      )
    } else {
      completionHandler()
    }
  }
}

/// Session-scoped iOS local notifications adapter (`@exact/notifications`, `local` slice)
/// conforming directly to the schema-generated `ExactNotificationsLocalSlice` protocol.
public final class ExactNotificationsSession: ExactNotificationsLocalSlice, @unchecked Sendable {
  public let packageId = "@exact/notifications"
  public let sliceName = "local"

  private let lock = NSLock()
  private let sessionId: UInt64
  private let generation: UInt64
  private let allowedSchemes: Set<String>
  private let allowedHosts: Set<String>
  private var center: (any ExactNotificationCenter)?
  private var delegateProxy: ExactNotificationsDelegateProxy?
  /// The router `delegateProxy` joined. The center holds its delegate weakly, so the
  /// sessions joined to a router keep it alive.
  private var router: ExactNotificationsCenterRouter?
  /// The requests that leave with the session. One with a time is not among them.
  private var scheduledIdentifiers: Set<String> = []
  /// The newest call for each reminder id, and the request it adds.
  private var newest: [String: (call: UInt64, request: String)] = [:]
  private var nextOpGeneration: UInt64 = 0
  private var destroyed = false
  /// Posts that passed the destroyed check and have not yet been recorded or swept, and the
  /// teardowns waiting for them.
  private var postsInFlight = 0
  private var drainWaiters: [CheckedContinuation<Void, Never>] = []

  /// Joins the center's router before returning, so a notification response the center
  /// delivers as soon as the session exists, such as the tap that cold-launched the app,
  /// reaches `onTap`.
  @MainActor
  public init(
    sessionId: UInt64,
    generation: UInt64,
    allowedSchemes: Set<String>,
    allowedHosts: Set<String>,
    center: any ExactNotificationCenter = UNUserNotificationCenter.current(),
    onTap: (@Sendable (ExactNotificationTap) -> Void)? = nil
  ) {
    self.sessionId = sessionId
    self.generation = generation
    self.allowedSchemes = Set(allowedSchemes.map { $0.lowercased() })
    self.allowedHosts = Set(allowedHosts.map { $0.lowercased() })
    self.center = center
    if let onTap {
      let proxy = ExactNotificationsDelegateProxy(
        sessionId: sessionId,
        generation: generation,
        allowedSchemes: self.allowedSchemes,
        allowedHosts: self.allowedHosts,
        onTap: onTap
      )
      self.delegateProxy = proxy
      self.router = ExactNotificationsCenterRouter.attach(proxy, to: center)
    }
  }

  public func scopedIdentifier(for id: String) -> String {
    "exact.\(sessionId).\(generation).\(id)"
  }

  /// The identifier of the request that a call adds, and the one of the other kind, whose place
  /// it takes: an id names one reminder.
  private func identifiers(for id: String, lasting: Bool) -> (added: String, replaced: String) {
    let (own, app) = (scopedIdentifier(for: id), exactAppReminder(id))
    return lasting ? (app, own) : (own, app)
  }

  /// Makes a call the newest for its reminder. Runs under the lock.
  private func claim(_ id: String, lasting: Bool) -> UInt64 {
    nextOpGeneration &+= 1
    newest[id] = (nextOpGeneration, identifiers(for: id, lasting: lasting).added)
    return nextOpGeneration
  }

  /// `claimed` is the number of a call that asked for the permission first.
  public func scheduleLocal(
    _ reminder: ExactLocalReminder,
    context: CallContext,
    claimed: UInt64? = nil
  ) async throws {
    guard context.sessionId == sessionId, context.generation == generation else {
      throw ModuleCallError.staleLease(leaseId: context.requestId)
    }
    if reminder.id.isEmpty || reminder.id.utf8.count > 128 {
      throw ModuleCallError.invalidArgument(
        field: "id",
        detail: "reminder id must be 1..=128 bytes"
      )
    }
    var validatedTapUrl: String?
    if let tapUrl = reminder.tapUrl {
      validatedTapUrl = try exactValidateNotificationTapUrl(
        tapUrl,
        allowedSchemes: allowedSchemes,
        allowedHosts: allowedHosts
      ).absoluteString
    }

    let (added, replaced) = identifiers(for: reminder.id, lasting: reminder.time != nil)
    let (targetCenter, call): ((any ExactNotificationCenter)?, UInt64) = try lock.withLock {
      // A later call for the id, or `cancelLocal`, came while the person read the question.
      let overtaken = claimed.map { newest[reminder.id]?.call != $0 } ?? false
      if destroyed || overtaken {
        throw ModuleCallError.cancelled(requestId: context.requestId)
      }
      postsInFlight += 1
      return (center, claimed ?? claim(reminder.id, lasting: reminder.time != nil))
    }
    defer { postSettled() }

    let content = UNMutableNotificationContent()
    content.title = reminder.title
    content.body = reminder.body
    content.sound = .default
    if let validatedTapUrl {
      content.userInfo["exact.tapUrl"] = validatedTapUrl
    }

    let trigger = reminder.time?.trigger()
    let request = UNNotificationRequest(identifier: added, content: content, trigger: trigger)
    guard let targetCenter else { return }
    // The system replaces a shown reminder only when the new one shows.
    if trigger != nil { targetCenter.removeDeliveredNotifications(withIdentifiers: [added]) }
    try await targetCenter.add(request)
    let (current, stays): (Bool, Bool) = lock.withLock {
      let latest = newest[reminder.id]
      let owned = !destroyed || reminder.time != nil
      guard latest?.call == call else { return (false, owned && latest?.request == added) }
      if owned, reminder.time == nil { scheduledIdentifiers.insert(added) }
      return (owned, owned)
    }
    if !stays { targetCenter.withdraw([added]) }
    guard current else { throw ModuleCallError.cancelled(requestId: context.requestId) }
    targetCenter.withdraw([replaced])
  }

  /// Ends one checked post; the last one out releases the teardowns waiting for it.
  private func postSettled() {
    let waiters: [CheckedContinuation<Void, Never>] = lock.withLock {
      postsInFlight -= 1
      guard postsInFlight == 0 else { return [] }
      defer { drainWaiters.removeAll() }
      return drainWaiters
    }
    for waiter in waiters { waiter.resume() }
  }

  /// Returns once every post that passed its check has been recorded or swept.
  private func postsDrained() async {
    await withCheckedContinuation { (waiter: CheckedContinuation<Void, Never>) in
      let drained = lock.withLock {
        if postsInFlight == 0 { return true }
        drainWaiters.append(waiter)
        return false
      }
      if drained { waiter.resume() }
    }
  }

  /// Removes this session's reminder and the one with a time that any session of the app left.
  public func cancelLocal(id: String, context: CallContext) throws {
    guard context.sessionId == sessionId, context.generation == generation else {
      throw ModuleCallError.staleLease(leaseId: context.requestId)
    }
    let own = scopedIdentifier(for: id)
    let targetCenter: (any ExactNotificationCenter)? = try lock.withLock {
      if destroyed {
        throw ModuleCallError.cancelled(requestId: context.requestId)
      }
      scheduledIdentifiers.remove(own)
      newest.removeValue(forKey: id)
      return center
    }
    targetCenter?.withdraw([own, exactAppReminder(id)])
  }

  public func scheduleLocal(
    context: CallContext,
    args: ExactNotifications_ScheduleLocalArgs
  ) async throws {
    try args.validate()
    let time = try ExactReminderTime(at: args.at, daily: args.daily)
    var claimed: UInt64?
    if args.requestPermission == true {
      guard context.sessionId == sessionId, context.generation == generation else {
        throw ModuleCallError.staleLease(leaseId: context.requestId)
      }
      guard context.userActivation, context.foreground else {
        throw ModuleCallError.grantDenied(capability: "userActivation")
      }
      guard let target = lock.withLock({ center }) else {
        throw ModuleCallError.cancelled(requestId: context.requestId)
      }
      claimed = lock.withLock { claim(args.id, lasting: time != nil) }
      guard try await target.requestAuthorization(options: [.alert, .sound]) else {
        throw ModuleCallError.custom(code: "PermissionDenied", message: "Notifications are off.")
      }
      try Task.checkCancellation()
    }
    try await scheduleLocal(
      ExactLocalReminder(id: args.id, title: args.title, body: args.body ?? "", time: time),
      context: context, claimed: claimed
    )
  }

  public func destroy(sessionId: UInt64) async {
    guard sessionId == self.sessionId else { return }
    await destroy().value
  }

  /// Detaches delegate handlers and cancels only notifications belonging to this session. A
  /// reminder with a time belongs to the app.
  /// Taps stop at once; the returned task completes when the session has left the router and
  /// every post that passed its check before teardown has been swept from the center.
  @discardableResult
  public func destroy() -> Task<Void, Never> {
    let (targetCenter, ids, proxy, joined):
      (
        (any ExactNotificationCenter)?, [String], ExactNotificationsDelegateProxy?,
        ExactNotificationsCenterRouter?
      ) = lock.withLock {
        destroyed = true
        let currentIds = Array(scheduledIdentifiers)
        scheduledIdentifiers.removeAll()
        defer {
          center = nil
          delegateProxy = nil
          router = nil
        }
        return (center, currentIds, delegateProxy, router)
      }
    proxy?.detach()
    if !ids.isEmpty {
      targetCenter?.withdraw(ids)
    }
    return Task { @MainActor in
      if let proxy, let joined, let targetCenter {
        joined.detach(proxy, from: targetCenter)
      }
      await self.postsDrained()
    }
  }
}
