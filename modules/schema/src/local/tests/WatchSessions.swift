import Foundation
import HealthKit

// Stop and end each require a separate callback, even on a quick restart.
@MainActor final class HKWorkoutSession {
  weak var delegate: Workout?
  var state = HKWorkoutSessionState.notStarted
  private(set) var failed = false
  let requests = AsyncStream<String>.makeStream()

  init(healthStore: HKHealthStore, configuration: HKWorkoutConfiguration) throws {}

  func startActivity(with date: Date) { state = .running }
  func stopActivity(with date: Date) { requests.continuation.yield("stop") }
  func end() { requests.continuation.yield("end") }

  func change(to next: HKWorkoutSessionState) {
    let previous = state
    state = next
    delegate?.workoutSession(self, didChangeTo: next, from: previous, date: Date())
  }

  func fail() {
    failed = true
    delegate?.workoutSession(self, didFailWithError: CancellationError())
  }
}

protocol HKWorkoutSessionDelegate {}
enum HKWorkoutSessionState { case notStarted, prepared, running, paused, stopped, ended }

struct HKHealthStore {
  static func isHealthDataAvailable() -> Bool { true }
  func requestAuthorization(toShare: [HKSampleType], read: [HKObjectType]) async throws {}
  func execute(_ query: HKQuery) {}
  func stop(_ query: HKQuery) {}
}

@MainActor class ExactModule { func destroy() {} }
struct CallContext {}
struct LocalWatchWorkout_StartWorkoutArgs {}
struct LocalWatchWorkout_StopWorkoutArgs {}
enum ModuleCallError: Error { case busy(resource: String) }

struct UIApplication {
  enum State { case active }
  static let shared = UIApplication()
  let applicationState = State.active
  static let didBecomeActiveNotification = Notification.Name("active")
}

enum WKApplication {
  static func shared() -> UIApplication { .shared }
  static let willResignActiveNotification = Notification.Name("inactive")
  static let didBecomeActiveNotification = UIApplication.didBecomeActiveNotification
}

protocol WCSessionDelegate: AnyObject {}
enum WCSessionActivationState { case notActivated, activated }

@MainActor final class WCSession {
  static let `default` = WCSession()
  static func isSupported() -> Bool { true }
  weak var delegate: WCSessionDelegate?
  var activationState = WCSessionActivationState.notActivated
  let isPaired = true
  let isWatchAppInstalled = true
  let isReachable = true
  var requests = 0
  func activate() {}

  func sendMessageData(
    _ data: Data, replyHandler: @escaping (Data) -> Void, errorHandler: @escaping (Error) -> Void
  ) {
    requests += 1
  }
}

extension Workout {
  fileprivate var current: HKWorkoutSession { session! }
  fileprivate var waitingForEnd: Bool { finishing != nil }
}

extension WatchWorkoutModule {
  @MainActor fileprivate func start() async throws -> HKWorkoutSession {
    try await startWorkout(context: .init(), args: .init())
    return workout!.current
  }
}

@MainActor
extension LiveWorkout {
  enum Finish { case ended, failedWhileStopping, failedWhileEnding }

  static func restart(_ finish: Finish) async throws {
    let watch = WatchWorkoutModule()
    defer { watch.destroy() }
    let previous = try await watch.start()
    var requests = previous.requests.stream.makeAsyncIterator()
    try await watch.stopWorkout(context: .init(), args: .init())
    let stop = await requests.next()
    precondition(stop == "stop")
    var pulse = watch.workoutPulse(context: .init()).makeAsyncIterator()
    let stopped = await pulse.next()
    let restart = Task {
      let next = try await watch.start()
      precondition(previous.failed || previous.state == .ended)
      return next
    }
    let starting = await pulse.next()
    precondition(stopped?.state == "stopped" && starting?.state == "starting")
    if finish != .failedWhileStopping {
      previous.change(to: .stopped)
      let end = await requests.next()
      precondition(end == "end" && previous.delegate?.waitingForEnd == true)
    }
    if finish == .ended {
      previous.change(to: .ended)
    } else {
      previous.fail()
    }
    let next = try await restart.value
    precondition(previous !== next && next.state == .running)
    next.state = .ended
  }

  static func failedStart() async throws {
    let watch = WatchWorkoutModule()
    defer { watch.destroy() }
    var pulse = watch.workoutPulse(context: .init()).makeAsyncIterator()
    let session = try await watch.start()
    session.state = .notStarted
    let waiting = await pulse.next()
    precondition(waiting?.state == "waiting")
    session.fail()
    let failed = await pulse.next()
    precondition(failed?.state == "failed")
    let next = try await watch.start()
    precondition(next !== session && next.state == .running)
    next.state = .ended
  }

  static func activation() async {
    let phone = WatchPulseModule()
    defer { phone.destroy() }
    let session = WCSession.default
    var page = phone.watchPulse(context: .init()).makeAsyncIterator()
    let link = session.delegate as! PhoneLink
    link.sessionWatchStateDidChange(session)
    link.sessionReachabilityDidChange(session)
    await withCheckedContinuation { c in DispatchQueue.main.async { c.resume() } }
    let opening = await page.next()
    precondition(opening?.state == "connecting" && session.requests == 0)
    session.activationState = .activated
    link.session(session, activationDidCompleteWith: .activated, error: nil)
    await withCheckedContinuation { c in DispatchQueue.main.async { c.resume() } }
    precondition(session.requests == 1)

    session.activationState = .notActivated
    var retry = phone.watchPulse(context: .init()).makeAsyncIterator()
    let connecting = await retry.next()
    precondition(connecting?.state == "connecting")
    let replacement = session.delegate as! PhoneLink
    replacement.session(
      session, activationDidCompleteWith: .notActivated, error: CancellationError())
    let lost = await retry.next()
    let done = await retry.next()
    precondition(lost?.state == "disconnected" && done == nil)
  }
}
