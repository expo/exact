import Foundation
import HealthKit

@MainActor
final class Workout: NSObject, HKWorkoutSessionDelegate {
  private let store = HKHealthStore()
  private var session: HKWorkoutSession?
  private var query: HKAnchoredObjectQuery?
  private var publish: ((Pulse) -> Void)?
  private var ended = false

  func start(_ publish: @escaping (Pulse) -> Void) async throws {
    let heart = HKQuantityType(.heartRate)
    try await store.requestAuthorization(toShare: [], read: [heart])
    try Task.checkCancellation()
    guard !ended else { throw CancellationError() }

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
      type: heart, predicate: predicate, anchor: nil, limit: HKObjectQueryNoLimit,
      resultsHandler: receive)
    query.updateHandler = receive
    self.query = query
    publish(Pulse(.waiting))
    session.startActivity(with: start)
    store.execute(query)
  }

  private nonisolated func receive(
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

  func end() {
    ended = true
    publish = nil
    if let query { store.stop(query) }
    query = nil
    session?.end()
    session = nil
  }

  nonisolated func workoutSession(
    _ workoutSession: HKWorkoutSession, didChangeTo toState: HKWorkoutSessionState,
    from fromState: HKWorkoutSessionState, date: Date
  ) {
    if toState == .ended {
      DispatchQueue.main.async { self.publish?(Pulse(.stopped)) }
    }
  }

  nonisolated func workoutSession(_ workoutSession: HKWorkoutSession, didFailWithError error: Error)
  {
    DispatchQueue.main.async { self.publish?(Pulse(.failed)) }
  }
}
