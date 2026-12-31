import UIKit

/// Calibrate once per foreground visit. The session clock counts sleep and Core Animation's
/// clock stops. Recalibration affects new starts only, including a new take after sleep.
@MainActor final class AnimationClock: NSObject {
  private var sessionZero = 0.0
  private var mediaZero = 0.0

  func attach(_ view: SessionView) {
    guard let session = view.session else { return }
    sessionZero = animationClockOrigin(session)
    calibrate()
    NotificationCenter.default.addObserver(
      self, selector: #selector(calibrate), name: UIScene.willEnterForegroundNotification,
      object: nil)
  }

  @objc private func calibrate() {
    mediaZero = CACurrentMediaTime() - (hostNow() - sessionZero) / 1000
  }

  /// Choose the occurrence of the wrapping millisecond count within 24 days of now.
  func start(_ ms: UInt32, at now: CFTimeInterval) -> CFTimeInterval {
    let elapsed = Int64(((now - mediaZero) * 1000).rounded())
    let delta = Int32(bitPattern: ms &- UInt32(truncatingIfNeeded: elapsed))
    return mediaZero + Double(elapsed + Int64(delta)) / 1000
  }
}
