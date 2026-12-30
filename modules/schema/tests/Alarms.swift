import Foundation

@MainActor class ExactModule {
  func destroy() {}
}

struct CallContext {
  enum Origin { case userGesture }
  let origin = Origin.userGesture
  let foreground = true
  let userActivation = true
}

enum ModuleCallError: Error {
  case declaredRefusal(reason: String)
  case permissionDenied(detail: String)
  case grantDenied(capability: String)
  case invalidArgument(field: String, detail: String)
  case busy(resource: String)
}

struct LocalAlarms_RequestAlarmPermissionArgs {}
struct LocalAlarms_ScheduleAlarmArgs {
  let tag = "tea"
  let title = "Tea"
  let at: Double? = nil
  let duration: Double? = 60000
  let snooze: Double? = nil
}
struct Tag { let tag = "tea" }
typealias LocalAlarms_CancelAlarmArgs = Tag
typealias LocalAlarms_PauseAlarmArgs = Tag
typealias LocalAlarms_ResumeAlarmArgs = Tag

struct AlarmReport: Sendable {
  let available: Bool
  let state: String
  let countdown: Bool
  let alarms: [AppAlarm]
}
struct AppAlarm: Sendable {
  let tag, title, state: String
  let at, duration, remaining, snooze: Double?
}

@MainActor final class Bundle {
  static let main = Bundle()
  var packaged = false
  func object(forInfoDictionaryKey key: String) -> Any? {
    if key == "NSAlarmKitUsageDescription" { return "Ring for tea." }
    return key == "ExactAlarmCountdown" ? packaged : true
  }
}

@MainActor enum UserDefaults {
  static let standard = Foundation.UserDefaults(suiteName: UUID().uuidString)!
}

@MainActor final class UIApplication {
  static let shared = UIApplication()
  static let didBecomeActiveNotification = Notification.Name("active")
  enum State { case active, inactive, background }
  var applicationState = State.active
}

struct ExactAlarmMetadata {}
struct AlarmAttributes<M> {}
struct AlarmPresentationState {
  struct Countdown { let fireDate: Date }
  struct Paused { let totalCountdownDuration, previouslyElapsedDuration: Double }
  enum Mode {
    case countdown(Countdown)
    case paused(Paused)
  }
  let alarmID: UUID
  let mode: Mode
}
struct Activity<M> {
  struct Content { let state: AlarmPresentationState }
  let content: Content
  @MainActor static var activities: [Self] {
    AlarmManager.shared.display.map { [Self(content: Content(state: $0))] } ?? []
  }
}

@MainActor final class AlarmManager {
  struct Alarm {
    enum State { case scheduled, countdown, paused, alerting }
    enum Schedule { case fixed(Date) }
    let id: UUID
    var state: State
    var schedule: Schedule?
  }
  enum Authorization { case authorized, denied, notDetermined }
  static let shared = AlarmManager()
  var authorizationState = Authorization.notDetermined
  var display: AlarmPresentationState?
  var schedules = 0
  var listed: [Alarm] = []
  var alarms: [Alarm] { get throws { listed } }
  var onPrompt: () -> Void = {}
  var onSchedule: () -> Void = {}
  let alarmUpdates = AsyncStream<Void> { $0.finish() }
  let authorizationUpdates = AsyncStream<Void> { $0.finish() }

  func requestAuthorization() async throws -> Authorization {
    await Task.yield()
    authorizationState = .authorized
    onPrompt()
    return authorizationState
  }
  func schedule(id: UUID, configuration: Double?) async throws -> UUID {
    schedules += 1
    listed.append(Alarm(id: id, state: .countdown))
    onSchedule()
    return id
  }
  func cancel(id: UUID) throws { listed.removeAll { $0.id == id } }
  func stop(id: UUID) throws { try cancel(id: id) }
  func pause(id: UUID) throws {
    display = nil
    listed[0].state = .paused
  }
  func resume(id: UUID) throws {
    display = nil
    listed[0].state = .countdown
  }
}

@main @MainActor struct Probe {
  static func main() async throws {
    alarm(15)
    let manager = AlarmManager.shared
    let app = UIApplication.shared
    let module = AlarmsModule()
    let call = CallContext()
    let key = "exact.alarms.records"
    defer {
      UserDefaults.standard.removeObject(forKey: key)
      module.destroy()
    }
    var failures = 0
    func check(_ ok: Bool, _ label: String) {
      if !ok {
        print("Failed", label)
        failures += 1
      }
    }
    func schedule() async throws {
      try await module.scheduleAlarm(context: call, args: .init())
    }
    var unavailable = module.alarmReport(context: call).makeAsyncIterator()
    check(await unavailable.next()?.available == false, "unpackaged")
    check(await unavailable.next() == nil, "stream completion")
    do {
      try await schedule()
      check(false, "packaging")
    } catch ModuleCallError.declaredRefusal {}
    Bundle.main.packaged = true
    var reports = module.alarmReport(context: call).makeAsyncIterator()
    check(await reports.next()?.state == "prompt", "observation without prompt")
    manager.onPrompt = { app.applicationState = .background }
    do {
      try await schedule()
      check(false, "background after prompt")
    } catch ModuleCallError.declaredRefusal {}
    check(manager.schedules == 0, "refuse before scheduling")
    app.applicationState = .active
    manager.onSchedule = { app.applicationState = .background }
    do {
      try await schedule()
      check(false, "background after schedule")
    } catch ModuleCallError.declaredRefusal {}
    check(manager.listed.isEmpty, "rollback")
    app.applicationState = .active
    manager.authorizationState = .notDetermined
    manager.onPrompt = { manager.authorizationState = .denied }
    do {
      try await schedule()
      check(false, "denied")
    } catch ModuleCallError.permissionDenied {
    } catch { check(false, "denial code") }

    manager.authorizationState = .notDetermined
    manager.onPrompt = { app.applicationState = .inactive }
    manager.onSchedule = {}
    try await schedule()
    let id = manager.listed[0].id
    manager.listed[0].state = .paused
    manager.display = .init(
      alarmID: id, mode: .paused(.init(totalCountdownDuration: 60, previouslyElapsedDuration: 40)))
    let before = Date().timeIntervalSince1970 * 1000
    try await module.resumeAlarm(context: call, args: .init())
    let end = await reports.next()?.alarms.first?.at ?? 0
    check(
      end >= before + 20000 && end <= Date().timeIntervalSince1970 * 1000 + 20000,
      "resume after external pause")
    try await module.pauseAlarm(context: call, args: .init())
    manager.listed[0].state = .countdown
    let fire = Date().addingTimeInterval(12)
    manager.display = .init(alarmID: id, mode: .countdown(.init(fireDate: fire)))
    try await module.pauseAlarm(context: call, args: .init())
    let left = await reports.next()?.alarms.first?.remaining ?? 0
    check(left >= fire.timeIntervalSinceNow * 1000 && left <= 12000, "pause after external resume")
    manager.listed = []
    var refreshed = module.alarmReport(context: call).makeAsyncIterator()
    check(
      await refreshed.next()?.alarms.isEmpty == true
        && UserDefaults.standard.dictionary(forKey: key)?.isEmpty == true, "prune")
    manager.authorizationState = .notDetermined
    manager.onPrompt = { withUnsafeCurrentTask { $0?.cancel() } }
    let cancelled = Task {
      try await module.requestAlarmPermission(context: call, args: .init())
    }
    do {
      _ = try await cancelled.value
      check(false, "cancelled")
    } catch is CancellationError {}
    manager.authorizationState = .notDetermined
    manager.onPrompt = { module.destroy() }
    do {
      _ = try await module.requestAlarmPermission(context: call, args: .init())
      check(false, "closed")
    } catch ModuleCallError.declaredRefusal {}
    exit(failures == 0 ? 0 : 1)
  }
}
