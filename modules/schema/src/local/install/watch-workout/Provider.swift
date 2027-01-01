import ExactAppModules
import ExactModules
import Foundation
import WatchConnectivity
import WatchKit

final class WatchWorkoutModule: ExactModule {
  private let link = WorkoutLink()
  private var workout: Workout?
  private var finishing: Task<Void, Never>?

  func workoutPulse(context: CallContext) -> AsyncStream<PulseReading> {
    link.feed.display.open()
  }

  func startWorkout(context: CallContext, args: LocalWatchWorkout_StartWorkoutArgs) async throws {
    guard workout == nil else { throw ModuleCallError.busy(resource: "workout") }
    let next = Workout()
    workout = next
    do {
      try await link.feed.start { [finishing] in
        await finishing?.value
        try await next.authorize()
      } begin: {
        try next.start { [weak self, weak next] pulse in
          guard let self, let next, workout === next else { return }
          if pulse.phase == .failed || pulse.phase == .stopped {
            stop(pulse)
          } else {
            link.feed.update(pulse)
          }
        }
      }
    } catch {
      guard workout === next else { return }
      stop(Pulse(.failed))
      throw error
    }
  }

  func stopWorkout(context: CallContext, args: LocalWatchWorkout_StopWorkoutArgs) async throws {
    stop(Pulse(.stopped))
  }

  private func stop(_ pulse: Pulse) {
    let previous = workout
    workout = nil
    if let task = previous?.end() { finishing = task }
    link.feed.update(pulse)
  }

  override func destroy() {
    stop(Pulse(.stopped))
    link.close()
  }
}

@MainActor
private final class WorkoutLink: NSObject, WCSessionDelegate {
  let feed = WorkoutFeed(visible: WKApplication.shared().applicationState == .active)

  override init() {
    super.init()
    let center = NotificationCenter.default
    center.addObserver(
      self, selector: #selector(sleep), name: WKApplication.willResignActiveNotification,
      object: nil)
    center.addObserver(
      self, selector: #selector(wake), name: WKApplication.didBecomeActiveNotification, object: nil)
    guard WCSession.isSupported(), WCSession.default.delegate == nil else { return }
    WCSession.default.delegate = self
    WCSession.default.activate()
  }

  @objc private func sleep() {
    feed.display.visible = false
    feed.disconnect()
  }

  @objc private func wake() { feed.display.visible = true }

  func close() {
    NotificationCenter.default.removeObserver(self)
    feed.disconnect()
    feed.display.close()
    if WCSession.isSupported(), WCSession.default.delegate === self {
      WCSession.default.delegate = nil
    }
  }

  nonisolated func session(
    _ session: WCSession, activationDidCompleteWith state: WCSessionActivationState, error: Error?
  ) {
    if let error { NSLog("WatchConnectivity activation failed: %@", error.localizedDescription) }
  }

  nonisolated func session(
    _ session: WCSession, didReceiveMessageData data: Data, replyHandler: @escaping (Data) -> Void
  ) {
    DispatchQueue.main.async {
      guard session.delegate === self, WKApplication.shared().applicationState == .active else {
        return replyHandler(Data())
      }
      self.feed.request(data) { bytes in
        replyHandler(WKApplication.shared().applicationState == .active ? bytes : Data())
      }
    }
  }
}
