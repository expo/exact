import ExactApp

final class StreamApp {
  private var kept: HTTP.StreamReply?

  func streamOp(_ op: String) async throws -> String {
    switch op {
    case "open":
      let reply = try await HTTP.get("https://api.example.test/stream").open()
      let mode = reply.header("x-mode") ?? ""
      let first = String(decoding: try await reply.chunk() ?? [], as: UTF8.self)
      let status = reply.status
      kept = reply
      return "\(status):\(mode):\(first)"
    case "next":
      guard let reply = kept else {
        throw ExactError.code("E_STATE", "no open stream")
      }
      let part = try await reply.chunk() ?? []
      return String(decoding: part, as: UTF8.self)
    case "rest":
      guard let reply = kept else {
        throw ExactError.code("E_STATE", "no open stream")
      }
      kept = nil
      var out = ""
      while let part = try await reply.chunk() {
        out += String(decoding: part, as: UTF8.self)
      }
      return "\(out):eof"
    case "whole":
      let reply = try await HTTP.get("https://api.example.test/stream").send()
      return "\(reply.status):\(try reply.text())"
    default:
      throw ExactError.code("E_BAD_OP", op)
    }
  }
}

let exactApp = exactExport(StreamApp.self, "streamOp")
