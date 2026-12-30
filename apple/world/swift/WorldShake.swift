import CoreMotion

@MainActor
struct WorldMotion {
  private lazy var sensor = CMMotionManager()
  private var reading: WorldShake?

  var available: Bool { mutating get { sensor.isAccelerometerAvailable } }

  mutating func listen(_ generation: UInt32, shaken: @escaping (Double) -> Void) {
    guard generation != (reading?.generation ?? 0) else { return }
    reading = nil
    if generation != 0 {
      reading = WorldShake(generation, sensor: sensor, shaken: shaken)
    }
  }
}

/// One uninterrupted subscription. A callback queued before stop holds only
/// a weak reference to this reading, even if the same view starts again.
@MainActor
final class WorldShake {
  let generation: UInt32
  private let sensor: CMMotionManager
  private var gravity = SIMD3<Double>.zero
  private var swing = SIMD3<Double>.zero
  private var last = Double.nan
  private var first = 0.0
  private var peak = -Double.infinity
  private var swings = 0
  private var done = false

  init(
    _ generation: UInt32, sensor: CMMotionManager,
    shaken: @escaping (Double) -> Void
  ) {
    self.generation = generation
    self.sensor = sensor
    guard sensor.isAccelerometerAvailable else { return }
    sensor.accelerometerUpdateInterval = 0.04
    sensor.startAccelerometerUpdates(to: .main) { [weak self] data, _ in
      MainActor.assumeIsolated {
        guard let self, let data else { return }
        let a = data.acceleration
        if self.sample(SIMD3(a.x, a.y, a.z) * 9.80665, data.timestamp * 1000) {
          shaken(data.timestamp)
        }
      }
    }
  }

  deinit {
    sensor.stopAccelerometerUpdates()
  }

  // LLP 1183.000 F5. Remove gravity before counting opposing swings (m/s², ms).
  private func sample(_ value: SIMD3<Double>, _ now: Double) -> Bool {
    guard (value.sum() + now).isFinite else { return false }
    let step = now - last
    last = now
    guard step >= 0 && step <= 500 else {
      gravity = value
      peak = -.infinity
      return false
    }
    gravity += (value - gravity) * step / (250 + step)
    let moved = value - gravity
    guard (moved * moved).sum() >= 12 * 12 else { return false }
    if now - peak > 500 {
      swings = 0
      first = now
      done = false
    }
    peak = now
    if swings == 0 || (moved * swing).sum() < 0 {
      swings += 1
      swing = moved
    }
    guard !done && swings >= 3 && now - first >= 150 else { return false }
    done = true
    return true
  }
}
