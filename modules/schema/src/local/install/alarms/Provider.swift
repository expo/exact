import ActivityKit
import AlarmKit
import ExactAppModules
import ExactModules
import Foundation
import SwiftUI
import UIKit

final class AlarmsModule: ExactModule {
  private var readers: [UUID: AsyncStream<AlarmReport>.Continuation] = [:]
  private var watching: [Task<Void, Never>] = []
  private var pending = Set<String>()
  private var closed = false

  private var packaged: Bool {
    guard !closed, Bundle.main.object(forInfoDictionaryKey: "ExactAlarmCountdown") as? Bool == true,
      Bundle.main.object(forInfoDictionaryKey: "NSSupportsLiveActivities") as? Bool == true,
      let purpose = Bundle.main.object(forInfoDictionaryKey: "NSAlarmKitUsageDescription")
        as? String,
      !purpose.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    else { return false }
    return true
  }

  private func admit(_ call: CallContext, activated: Bool = true) throws {
    try Task.checkCancellation()
    guard packaged else {
      throw ModuleCallError.declaredRefusal(reason: "Alarm countdown is not packaged.")
    }
    // The system permission alert can briefly leave the foreground app inactive.
    if activated
      && !(call.foreground && call.userActivation && call.origin == .userGesture
        && UIApplication.shared.applicationState != .background)
    {
      throw ModuleCallError.declaredRefusal(reason: "Start an alarm from a foreground user action.")
    }
  }

  private var unsupported: ModuleCallError { .declaredRefusal(reason: "Alarms need iOS 26.") }

  func alarmReport(context: CallContext) -> AsyncStream<AlarmReport> {
    let id = UUID()
    let (stream, reader) = AsyncStream<AlarmReport>.makeStream(bufferingPolicy: .bufferingNewest(1))
    guard #available(iOS 26.0, *), packaged else {
      reader.yield(AlarmReport(available: false, state: "unknown", countdown: false, alarms: []))
      reader.finish()
      return stream
    }
    readers[id] = reader
    reader.onTermination = { [weak self] _ in
      Task { @MainActor in
        self?.readers[id] = nil
        if self?.readers.isEmpty == true { self?.stop() }
      }
    }
    if watching.isEmpty {
      watching = [
        Task { @MainActor [weak self] in
          for await _ in AlarmManager.shared.alarmUpdates { self?.publish() }
        },
        Task { @MainActor [weak self] in
          for await _ in AlarmManager.shared.authorizationUpdates { self?.publish() }
        },
        Task { @MainActor [weak self] in
          for await _ in NotificationCenter.default.notifications(
            named: UIApplication.didBecomeActiveNotification
          ).map({ _ in true }) { self?.publish() }
        },
      ]
    }
    publish()
    return stream
  }

  private func stop() {
    watching.forEach { $0.cancel() }
    watching.removeAll()
  }

  override func destroy() {
    closed = true
    stop()
    for reader in readers.values { reader.finish() }
    readers.removeAll()
  }

  @available(iOS 26.0, *)
  private var authorization: String {
    switch AlarmManager.shared.authorizationState {
    case .authorized: "granted"
    case .denied: "denied"
    default: "prompt"
    }
  }

  @available(iOS 26.0, *)
  private func publish() {
    guard !readers.isEmpty else { return }
    let status = authorization
    let report = AlarmReport(
      available: true, state: status, countdown: true, alarms: status == "granted" ? alarms() : [])
    for reader in readers.values { reader.yield(report) }
  }

  func requestAlarmPermission(
    context call: CallContext, args: LocalAlarms_RequestAlarmPermissionArgs
  ) async throws -> String {
    try admit(call)
    guard #available(iOS 26.0, *) else { throw unsupported }
    if authorization == "prompt" {
      _ = try await AlarmManager.shared.requestAuthorization()
      try admit(call)
    }
    publish()
    return authorization
  }

  private static let recordsKey = "exact.alarms.records"
  private var records: [String: [String: Any]] {
    get {
      UserDefaults.standard.dictionary(forKey: Self.recordsKey) as? [String: [String: Any]] ?? [:]
    }
    set { UserDefaults.standard.set(newValue, forKey: Self.recordsKey) }
  }

  private func nowMs() -> Double { Date().timeIntervalSince1970 * 1000 }

  @available(iOS 26.0, *)
  private func alarms() -> [AppAlarm] {
    guard let listed = try? AlarmManager.shared.alarms else { return [] }
    let byId = Dictionary(listed.map { ($0.id.uuidString, $0) }, uniquingKeysWith: { a, _ in a })
    // What the Live Activities say of each alarm's time, after the person touched it.
    var shown: [String: AlarmPresentationState.Mode] = [:]
    for activity in Activity<AlarmAttributes<ExactAlarmMetadata>>.activities {
      shown[activity.content.state.alarmID.uuidString] = activity.content.state.mode
    }
    var kept = records
    var out: [AppAlarm] = []
    for (tag, record) in records.sorted(by: { $0.key < $1.key }) {
      guard let id = record["id"] as? String, let alarm = byId[id] else {
        kept[tag] = nil
        continue
      }
      let state: String =
        switch alarm.state {
        case .scheduled: "scheduled"
        case .countdown: "countdown"
        case .paused: "paused"
        case .alerting: "alerting"
        @unknown default: "scheduled"
        }
      // A countdown that follows a ring is the system's Repeat or Snooze, which the app did not start: it began
      // when the ring ended, which `alarmUpdates` reports at once, and runs `snooze` (D4).
      var current = record
      if state == "countdown", record["seen"] as? String == "alerting",
        let snooze = record["snooze"] as? Double
      {
        current["at"] = nowMs() + snooze
        current["remaining"] = nil
      }
      current["seen"] = state
      if !NSDictionary(dictionary: current).isEqual(to: record) { kept[tag] = current }
      var at: Any = current["at"] ?? NSNull()
      var remaining: Any = current["remaining"] ?? NSNull()
      // A countdown's end already past is a record the system's UI moved while the app did not run: unknown.
      if state == "countdown", let end = at as? Double, end <= nowMs() { at = NSNull() }
      // The Live Activity's time wins where its mode is the alarm's state; it lags a change the app made, and
      // then the record is the current one.
      switch shown[id] {
      case .countdown(let c)? where state == "countdown":
        at = c.fireDate.timeIntervalSince1970 * 1000
        remaining = NSNull()
      case .paused(let p)? where state == "paused":
        at = NSNull()
        remaining = (p.totalCountdownDuration - p.previouslyElapsedDuration) * 1000
      default:
        if case .fixed(let date)? = alarm.schedule, state == "scheduled" {
          at = date.timeIntervalSince1970 * 1000
        }
      }
      out.append(
        AppAlarm(
          tag: tag, title: record["title"] as? String ?? "", state: state,
          at: at as? Double, duration: record["duration"] as? Double,
          remaining: remaining as? Double, snooze: record["snooze"] as? Double))
    }
    if !NSDictionary(dictionary: kept).isEqual(to: records) { records = kept }
    return out
  }

  func scheduleAlarm(context call: CallContext, args: LocalAlarms_ScheduleAlarmArgs) async throws {
    try admit(call)
    guard #available(iOS 26.0, *) else { throw unsupported }
    let tag = args.tag
    let title = args.title
    let at = args.at
    let duration = args.duration
    let snooze = args.snooze
    guard !tag.isEmpty, tag.utf8.count <= 256,
      !title.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
      (at == nil) != (duration == nil), at.map({ $0.isFinite && $0 > nowMs() }) ?? true,
      [duration, snooze].compactMap({ $0 }).allSatisfy({ $0.isFinite && $0 >= 1000 })
    else {
      throw ModuleCallError.invalidArgument(
        field: "alarm",
        detail: "Use a tag, a title, and either a future time or a duration of at least a second.")
    }
    guard pending.insert(tag).inserted else { throw ModuleCallError.busy(resource: tag) }
    defer { pending.remove(tag) }
    let manager = AlarmManager.shared
    if manager.authorizationState == .notDetermined { _ = try await manager.requestAuthorization() }
    try admit(call)
    guard manager.authorizationState == .authorized else {
      throw ModuleCallError.permissionDenied(detail: "Alarms are off for this app.")
    }
    guard at.map({ $0 > nowMs() }) ?? true else {
      throw ModuleCallError.invalidArgument(field: "at", detail: "Alarm time has passed.")
    }
    let tint = Color.accentColor
    let text = { (s: String) in LocalizedStringResource(String.LocalizationValue(s)) }
    // The second button only with `snooze`: Snooze for an alarm at a time, Repeat for a countdown (D3).
    let second = snooze.map { _ in
      AlarmButton(
        text: text(duration == nil ? "Snooze" : "Repeat"), textColor: tint,
        systemImageName: duration == nil ? "zzz" : "repeat")
    }
    let alert: AlarmPresentation.Alert
    if #available(iOS 26.1, *) {
      alert = .init(
        title: text(title), secondaryButton: second,
        secondaryButtonBehavior: second.map { _ in .countdown })
    } else {
      // Before 26.1 the alert takes a Stop button, which 26.1 makes the system's (D3).
      alert = .init(
        title: text(title),
        stopButton: AlarmButton(
          text: text("Stop"), textColor: .white, systemImageName: "stop.circle"),
        secondaryButton: second, secondaryButtonBehavior: second.map { _ in .countdown })
    }
    let presentation = AlarmPresentation(
      alert: alert,
      countdown: .init(title: text(title)),
      paused: .init(
        title: text(title),
        resumeButton: AlarmButton(
          text: text("Resume"), textColor: tint, systemImageName: "play.fill")))
    let attributes = AlarmAttributes<ExactAlarmMetadata>(
      presentation: presentation, metadata: ExactAlarmMetadata(), tintColor: tint)
    var configuration: AlarmManager.AlarmConfiguration<ExactAlarmMetadata>
    if let duration {
      configuration = .init(
        countdownDuration: .init(preAlert: duration / 1000, postAlert: snooze.map { $0 / 1000 }),
        attributes: attributes)
    } else {
      configuration = .init(
        countdownDuration: snooze.map { .init(preAlert: nil, postAlert: $0 / 1000) },
        schedule: .fixed(Date(timeIntervalSince1970: (at ?? 0) / 1000)), attributes: attributes)
    }
    let id = UUID()
    _ = try await manager.schedule(id: id, configuration: configuration)
    do {
      try admit(call)
      if let old = alarmID(tag), try manager.alarms.contains(where: { $0.id == old }) {
        try manager.cancel(id: old)
      }
    } catch {
      try? manager.cancel(id: id)
      throw error
    }
    var record: [String: Any] = ["id": id.uuidString, "title": title]
    record["snooze"] = snooze
    record["duration"] = duration
    record["at"] = duration.map { nowMs() + $0 } ?? at
    records[tag] = record
    publish()
  }

  private func alarmID(_ tag: String) -> UUID? {
    (records[tag]?["id"] as? String).flatMap(UUID.init(uuidString:))
  }

  func cancelAlarm(context call: CallContext, args: LocalAlarms_CancelAlarmArgs) async throws {
    try admit(call, activated: false)
    guard #available(iOS 26.0, *) else { throw unsupported }
    guard !pending.contains(args.tag) else { throw ModuleCallError.busy(resource: args.tag) }
    guard let id = alarmID(args.tag) else { return }
    let manager = AlarmManager.shared
    if let alarm = try manager.alarms.first(where: { $0.id == id }) {
      try manager.cancel(id: id)
      if alarm.state == .alerting, try manager.alarms.contains(where: { $0.id == id }) {
        try manager.stop(id: id)
      }
    }
    records[args.tag] = nil
    publish()
  }

  func pauseAlarm(context call: CallContext, args: LocalAlarms_PauseAlarmArgs) async throws {
    try admit(call, activated: false)
    try pause(args.tag, resume: false)
  }

  func resumeAlarm(context call: CallContext, args: LocalAlarms_ResumeAlarmArgs) async throws {
    try admit(call)
    try pause(args.tag, resume: true)
  }

  private func pause(_ tag: String, resume: Bool) throws {
    guard #available(iOS 26.0, *) else { throw unsupported }
    guard !pending.contains(tag) else { throw ModuleCallError.busy(resource: tag) }
    guard let id = alarmID(tag),
      let alarm = try AlarmManager.shared.alarms.first(where: { $0.id == id }),
      alarm.state == (resume ? .paused : .countdown)
    else {
      throw ModuleCallError.declaredRefusal(reason: "No matching countdown.")
    }
    var record = records[tag] ?? [:]
    // Capture the system time before the transition changes the Live Activity.
    let mode = Activity<AlarmAttributes<ExactAlarmMetadata>>.activities
      .first { $0.content.state.alarmID == id }?.content.state.mode
    switch mode {
    case .paused(let p)? where resume:
      record["remaining"] = (p.totalCountdownDuration - p.previouslyElapsedDuration) * 1000
    case .countdown(let c)? where !resume:
      record["at"] = c.fireDate.timeIntervalSince1970 * 1000
    default: break
    }
    if resume {
      try AlarmManager.shared.resume(id: id)
      let left = record["remaining"] as? Double ?? 0
      record["at"] = nowMs() + left
      record["remaining"] = nil
    } else {
      try AlarmManager.shared.pause(id: id)
      let at = record["at"] as? Double ?? nowMs()
      record["remaining"] = max(0, at - nowMs())
      record["at"] = nil
    }
    records[tag] = record
    publish()
  }
}
