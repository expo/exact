import ExactApp

final class UploadApp {
  func uploadOp(_ op: String) async throws -> String {
    switch op {
    case "stream":
      let (tx, body) = HTTP.bodyChannel()
      try spawn {
        try? await tx.send("{\"part\":\"A-")
        try? await tx.send("B\"}")
        tx.close()
      }
      let reply = try await HTTP.post("https://api.example.test/stream-up")
        .bodyStream(body)
        .send()
      return "\(reply.status):\(try reply.text())"
    case "file":
      try await Files.Private.write("up.txt", string: "{\"v\":123456}")
      let reply = try await HTTP.put("https://api.example.test/file-up")
        .bodyFile("up.txt")
        .send()
      return "\(reply.status):\(try reply.text())"
    case "range":
      let reply = try await HTTP.put("https://api.example.test/range-up")
        .bodyFileRange("up.txt", start: 5, length: 6)
        .send()
      return "\(reply.status):\(try reply.text())"
    case "download":
      let saved = try await HTTP.get("https://api.example.test/download")
        .saveToFile("saved.txt")
      let content = try await Files.Private.readString("saved.txt") ?? ""
      return "\(saved.bytesWritten):\(content)"
    default:
      throw ExactError.code("E_BAD_OP", op)
    }
  }
}

let exactApp = exactExport(UploadApp.self, "uploadOp")
