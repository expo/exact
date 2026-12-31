import ExactApp

final class WsApp {
  private var kept: Socket?

  func wsOp(_ op: String) async throws -> String {
    switch op {
    case "open":
      let sock = try await Socket.connect("wss://chat.example.test/live")
        .protocol("chat.v1")
        .open()
      let proto = sock.protocol
      guard case .text(let first) = try await sock.recv() else {
        throw ExactError.code("E_MSG", "expected opening text message")
      }
      kept = sock
      return "\(proto):\(first)"
    case "exchange":
      guard let sock = kept else {
        throw ExactError.code("E_STATE", "no open socket")
      }
      try await sock.sendText("ping-from-app")
      guard case .text(let second) = try await sock.recv() else {
        throw ExactError.code("E_MSG", "expected reply text message")
      }
      return second
    case "close":
      guard let sock = kept else {
        throw ExactError.code("E_STATE", "no open socket")
      }
      kept = nil
      let info = try await sock.close(code: 4001, reason: "done")
      return "closed:\(info.code):\(info.reason)"
    case "denied":
      do {
        _ = try await Socket.connect("wss://evil.example.test/nope").open()
        throw ExactError.code("E_UNEXPECTED", "denied socket succeeded")
      } catch {
        return "denied"
      }
    default:
      throw ExactError.code("E_BAD_OP", op)
    }
  }
}

let exactApp = exactExport(WsApp.self, "wsOp")
