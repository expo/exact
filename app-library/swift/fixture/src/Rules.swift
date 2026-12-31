// Answers the sources of `app-library/fixtures/net_rules.rs`, which state what a kit does when a
// task waits on the host, stops waiting, or ends.

import ExactApp

private func code(_ error: any Error) -> String {
  switch error {
  case let error as ExactError: return error.code
  case let error as HTTP.Error: return error.code
  case let error as Socket.Error: return error.code
  default: return "\(error)"
  }
}

/// Reads for a moment. The host ends it, and most often nothing has arrived by then.
@discardableResult
private func readBriefly<T: Sendable>(
  _ read: @escaping @Sendable () async throws -> T?
) async -> T? {
  do {
    return try await withTimeout(milliseconds: 1, operation: read)
  } catch {
    return nil
  }
}

private func text(_ message: Socket.Message?) -> String {
  if case .text(let text)? = message { return text }
  return "none"
}

private func text(_ bytes: [UInt8]?) -> String {
  bytes.map { String(decoding: $0, as: UTF8.self) } ?? "none"
}

final class Rules {
  private var kept: Socket?

  func call(source: String) async throws -> Value {
    switch source {
    case "rules open and keep":
      kept = try await Socket.connect("wss://chat.test/live").open()
      try await sleep(milliseconds: 3_600_000)
      return .unit

    case "rules read kept":
      return .text(text(try await kept?.recv()))

    case "rules two socket readers":
      let socket = try await Socket.connect("wss://chat.test/live").open()
      async let first = socket.recv()
      async let second = socket.recv()
      return .text(try await [text(first), text(second)].sorted().joined(separator: " "))

    case "rules two reply readers":
      let reply = try await HTTP.get("https://api.test/").open()
      async let first = reply.chunk()
      async let second = reply.chunk()
      try await sleep(milliseconds: 1)
      return .text(try await [text(first), text(second)].sorted().joined(separator: " "))

    case "rules stopped read":
      let reply = try await HTTP.get("https://api.test/").open()
      await readBriefly { try await reply.chunk() }
      try await sleep(milliseconds: 1)
      return .text(text(try await reply.chunk()))

    case "rules read in time":
      let reply = try await HTTP.get("https://api.test/").open()
      if let first = await readBriefly({ try await reply.chunk() }) { return .text(text(first)) }
      return .text(text(try await reply.chunk()))

    case "rules refused upload":
      let (sender, body) = HTTP.bodyChannel()
      async let waiting = sendCode(sender)
      let reply = try await HTTP.post("https://api.test/").bodyStream(body).open()
      while try await reply.chunk() != nil {}
      let first = await waiting
      return .text("\(reply.status) \(first) \(await sendCode(sender))")

    case "rules closed upload":
      let (sender, body) = HTTP.bodyChannel()
      async let waiting = sendCode(sender)
      let reply = try await HTTP.post("https://api.test/").bodyStream(body).open()
      sender.close()
      return .text("\(reply.status) \(await waiting)")

    case "rules package bytes":
      var views: [[UInt8]] = []
      let args = Value.list([Packages.encodeBytes(Array("to".utf8), views: &views)])
      var (value, back) = try await Packages.call(
        package: "@test/bytes", operation: "send", args: args, views: views)
      return .text(text(Packages.decodeBytes(value, views: &back)))

    case "rules package events":
      let events = try subscribe()
      await readBriefly { try await events.next() }
      _ = try await Packages.call(package: "@test/bytes", operation: "go", args: .list([]))
      var heard: [String] = []
      do {
        while let event = try await events.next() { heard.append(event) }
      } catch {
        heard.append(code(error))
      }
      return .text(heard.joined(separator: " "))

    case "rules stopped event":
      let events = try subscribe()
      await readBriefly { try await events.next() }
      try await sleep(milliseconds: 1)
      return .text(try await events.next() ?? "none")

    case "rules http error":
      do {
        _ = try await HTTP.get("https://api.test/").open()
      } catch let error as HTTP.Error {
        return .text("\(error.code) \(error.kind == .unsent ? "unsent" : "\(error.kind)")")
      }

    case "rules socket error":
      do {
        _ = try await Socket.connect("wss://chat.test/live").open()
      } catch let error as Socket.Error {
        let kind = error.kind == .httpStatus ? "http status" : "\(error.kind)"
        return .text("\(error.code) \(kind) \(error.status ?? 0)")
      }

    case "rules transfer error":
      do {
        _ = try await HTTP.backgroundTransfers()
      } catch let error as HTTP.Error {
        let kind = error.kind == .refusedByGrant ? "refused by grant" : "\(error.kind)"
        return .text("\(error.code) \(kind)")
      }

    default:
      break
    }
    throw ExactError.code("E_ARGUMENTS", source)
  }
}

private func subscribe() throws -> PackageEvents<String> {
  try Packages.subscribe(package: "@test/bytes", event: "news", args: .list([])) { value, _ in
    value.text
  }
}

private func sendCode(_ sender: HTTP.BodySender) async -> String {
  do {
    try await sender.send("nobody reads this")
    return "sent"
  } catch {
    return code(error)
  }
}
