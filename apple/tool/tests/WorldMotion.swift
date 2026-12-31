import Foundation

struct WorldView {
  let handle: Bool?
  let accelerometerAvailable: Bool
  let isShader = false
  let surfaceName = "world"
  func postMessage(_ text: String) {}
}

final class SessionView {
  let session: Int? = 1
  let views: [UInt32: Any] = [
    1: WorldView(handle: true, accelerometerAvailable: true),
    2: WorldView(handle: true, accelerometerAvailable: false),
    3: WorldView(handle: false, accelerometerAvailable: true),
  ]
  var answers: [Bool?] = []
  var takes = 0
  var reads = 0
  func take() { takes += 1 }

  func exact_session_take_surface_message(
    _ s: Int, _ t: inout UnsafePointer<UInt8>?, _ tl: inout Int,
    _ m: inout UnsafePointer<UInt8>?, _ ml: inout Int
  ) -> Bool { false }

  func exact_world_gamepad_ready(_ ready: Bool, _ enabled: inout Bool) -> Bool { ready }

  func exact_session_motion_target(_ s: Int, _ node: inout UInt32) -> Bool {
    reads += 1
    guard reads <= 6 else { exit(3) }
    node = UInt32(answers.count + 1)
    return node <= 4
  }

  func exact_session_answer_motion(_ s: Int, _ ready: Bool, _ available: Bool) -> Bool {
    answers.append(ready ? available : nil)
    return true
  }

  // Generated commands
}

let host = SessionView()
host.drainWorldCommands()
guard host.answers == [true, false, nil, nil] else {
  print("Expected four answers in one drain, got", host.answers)
  exit(1)
}
host.drainWorldCommands()
DispatchQueue.main.async {
  exit(host.takes == 1 ? 0 : 2)
}
dispatchMain()
