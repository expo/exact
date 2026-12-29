import Foundation
import HealthKit

@MainActor
final class Workout: NSObject, HKWorkoutSessionDelegate {
  private lazy var store = HKHealthStore()
  private var session: HKWorkoutSession?
  private var query: HKAnchoredObjectQuery?
  private var publish: ((Pulse) -> Void)?
  private var finishing: CheckedContinuation<Void, Never>?
  private var requested: HKWorkoutSessionState?

  func authorize() async throws {
    guard HKHealthStore.isHealthDataAvailable() else { throw HKError(.errorHealthDataUnavailable) }
    try await store.requestAuthorization(toShare: [], read: [HKQuantityType(.heartRate)])
  }

  func start(_ publish: @escaping (Pulse) -> Void) throws {
    let config = HKWorkoutConfiguration()
    config.activityType = .other
    let session = try HKWorkoutSession(healthStore: store, configuration: config)
    self.session = session
    self.publish = publish
    session.delegate = self
    let start = Date()
    let predicate = HKQuery.predicateForSamples(
      withStart: start, end: nil, options: .strictStartDate)
    let query = HKAnchoredObjectQuery(
      type: HKQuantityType(.heartRate), predicate: predicate, anchor: nil,
      limit: HKObjectQueryNoLimit,
      resultsHandler: receive)
    query.updateHandler = receive
    self.query = query
    publish(Pulse(.waiting))
    session.startActivity(with: start)
    store.execute(query)
  }

  @Sendable private nonisolated func receive(
    _ query: HKAnchoredObjectQuery, samples: [HKSample]?, deleted: [HKDeletedObject]?,
    anchor: HKQueryAnchor?, error: Error?
  ) {
    if error != nil {
      DispatchQueue.main.async { self.publish?(Pulse(.failed)) }
      return
    }
    guard let sample = samples?.max(by: { $0.endDate < $1.endDate }) as? HKQuantitySample
    else { return }
    let bpm = sample.quantity.doubleValue(for: .count().unitDivided(by: .minute()))
    let pulse = Pulse(.live, bpm: bpm.rounded(), measured: sample.endDate)
    DispatchQueue.main.async { self.publish?(pulse) }
  }

  func end() -> Task<Void, Never>? {
    publish = nil
    if let query { store.stop(query) }
    query = nil
    guard session != nil else { return nil }
    return Task {
      guard let session else { return }
      await withCheckedContinuation { continuation in
        finishing = continuation
        finish(session)
      }
    }
  }

  private func finish(_ session: HKWorkoutSession) {
    switch session.state {
    case .notStarted, .prepared:
      // startActivity is asynchronous. Wait until it can be stopped.
      return
    case .running, .paused:
      if requested == nil {
        requested = .stopped
        session.stopActivity(with: Date())
      }
    case .stopped: requestEnd(session)
    case .ended: complete()
    @unknown default: requestEnd(session)
    }
  }

  private func requestEnd(_ session: HKWorkoutSession) {
    guard requested != .ended, session.state != .ended else { return }
    requested = .ended
    session.end()
  }

  private func complete() {
    session = nil
    finishing?.resume()
    finishing = nil
  }

  nonisolated func workoutSession(
    _ workoutSession: HKWorkoutSession, didChangeTo toState: HKWorkoutSessionState,
    from fromState: HKWorkoutSessionState, date: Date
  ) {
    DispatchQueue.main.async {
      if self.finishing != nil {
        self.finish(workoutSession)
      } else if toState == .ended || toState == .stopped {
        self.publish?(Pulse(.stopped))
      }
    }
  }

  nonisolated func workoutSession(_ workoutSession: HKWorkoutSession, didFailWithError error: Error)
  {
    DispatchQueue.main.async {
      guard let session = self.session else { return }
      // A failed session may never send another state change.
      self.requestEnd(session)
      self.complete()
      self.publish?(Pulse(.failed))
    }
  }
}
