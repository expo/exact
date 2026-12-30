import Foundation

// Keep the callback after stop to model samples already queued on main.
final class CMMotionManager {
  static let created = Notification.Name("sensor created")
  init() { NotificationCenter.default.post(name: Self.created, object: self) }

  struct Data {
    let timestamp: Double
    let acceleration: SIMD3<Double>
  }

  var accelerometerUpdateInterval = 0.0
  var isAccelerometerAvailable = true
  var stopped = true
  var send: ((Data?, Error?) -> Void)?

  func startAccelerometerUpdates(
    to queue: OperationQueue, withHandler handler: @escaping (Data?, Error?) -> Void
  ) {
    precondition(queue === OperationQueue.main && accelerometerUpdateInterval == 0.04)
    stopped = false
    send = handler
  }

  func stopAccelerometerUpdates() {
    stopped = true
  }
}

@main
struct WorldShakeTests {
  @MainActor static func main() throws {
    let text = try String(contentsOfFile: CommandLine.arguments[1], encoding: .utf8)
    var count = 0
    var traces = 0
    for trace in text.components(separatedBy: "\n= ").dropFirst() {
      var lines = trace.split(separator: "\n")[...]
      let header = lines.removeFirst().split(separator: " ")
      for sign in [-1.0, 1.0] {
        let sensor = CMMotionManager()
        var reading: WorldShake? = WorldShake(1, sensor: sensor) { _ in count += 1 }
        precondition(reading?.generation == 1)
        let samples = lines.map { line -> CMMotionManager.Data in
          let v = line.split(separator: " ").map { Double($0)! }
          return .init(
            timestamp: v[0] / 1000, acceleration: SIMD3(v[1], v[2], v[3]) * sign / 9.80665)
        }
        if header[0] == "shake" { WorldView.check(samples) }
        count = 0
        for sample in samples { sensor.send!(sample, nil) }
        precondition(count == Int(header[1]), String(header[0]))
        reading = nil
        precondition(sensor.stopped)
        for sample in samples { sensor.send!(sample, nil) }
        precondition(count == Int(header[1]))
      }
      traces += 1
    }
    precondition(traces >= 11)
    let missing = CMMotionManager()
    missing.isAccelerometerAvailable = false
    let reading = WorldShake(1, sensor: missing) { _ in preconditionFailure() }
    precondition(reading.generation == 1 && missing.send == nil)
  }
}
