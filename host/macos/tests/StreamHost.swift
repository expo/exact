import AppKit

// What the readers of declared streams need from an app.

final class SessionView: NSObject {
  var session: UnsafeMutableRawPointer? = .init(bitPattern: 1)
  func take() {}
}

typealias Emit =
  @convention(c) (
    UnsafeMutableRawPointer?, UInt32, UInt64, UInt32, UInt32, UnsafePointer<UInt8>?, Int
  ) -> Void

/// Stands in for the engine. It asks for the next bytes at once and records what arrives.
final class Engine {
  var commands: [(kind: UInt32, id: UInt64, idle: UInt32, wait: UInt32, request: String)] = []
  var heard: [UInt64: [String]] = [:], bodies: [UInt64: String] = [:], largest = 0
  let names = ["open", "bytes", "closed", "idle", "failed", "message", "sent", "refused"]

  /// The WebSocket whose request ends with its first message.
  var retired: UInt64 = 0
  var opened: (UInt64) -> Void = { _ in }

  func receive(_ id: UInt64, _ kind: UInt32, _ status: UInt16, _ text: String) {
    guard kind == 1 else {
      let told = [4, 5, 7].contains(kind) ? String(text.prefix(60)) : "\(status)"
      heard[id, default: []].append("\(names[Int(kind)]) \(told)")
      if kind == 0 { opened(id) }
      if kind == 5 { commands.append((id == retired ? 2 : 1, id, 0, 0, "")) }
      return
    }
    largest = max(largest, text.utf8.count)
    bodies[id, default: ""] += text
    // Connection 5 belongs to a request that ends with the first bytes.
    commands.append((id == 5 ? 2 : 1, id, 0, 0, ""))
  }
}

let engine = Engine()

func takeEventStreams(
  _: UnsafeMutableRawPointer?, _ context: UnsafeMutableRawPointer?, _ emit: Emit
) -> Bool {
  let commands = engine.commands
  engine.commands = []
  for c in commands {
    let bytes = Array(c.request.utf8)
    emit(context, c.kind, c.id, c.idle, c.wait, bytes, bytes.count)
  }
  return false
}

func sendEventStream(
  _: UnsafeMutableRawPointer?, _ id: UInt64, _ kind: UInt32, _ status: UInt16,
  _ bytes: UnsafePointer<UInt8>?, _ count: Int, _: Double
) -> Bool {
  let text = String(decoding: UnsafeBufferPointer(start: bytes, count: count), as: UTF8.self)
  engine.receive(id, kind, status, text)
  return true
}
