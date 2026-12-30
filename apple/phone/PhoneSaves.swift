import CryptoKit
import Network
import UIKit

// Only the standalone phone template has this client. A connection can carry one save and reply.
private struct Pairing: Decodable {
  let host: String
  let port: UInt16
  let identity: [UInt8]
  let key: [UInt8]

  func exchange(
    _ connection: NWConnection, apply: @escaping @MainActor (Data, Data) async -> String?
  ) async throws {
    typealias MAC = HMAC<SHA256>
    let secret = SymmetricKey(data: key)
    let random = SymmetricKey(size: .bits256).withUnsafeBytes { Data($0) }
    let hello = Data(identity) + random
    try await connection.write(hello)
    let challenge = try await connection.read(64)
    func message(_ role: String) -> Data { Data(role.utf8) + hello + challenge.prefix(32) }
    func derive(_ role: String) -> Data {
      Data(MAC.authenticationCode(for: message(role), using: secret))
    }
    guard
      MAC.isValidAuthenticationCode(
        challenge.suffix(32), authenticating: message("mac"), using: secret)
    else { throw CocoaError(.fileReadCorruptFile) }
    try await connection.write(derive("phone"))

    let length = try await connection.read(4).integer
    guard (28...((1 << 24) + 28)).contains(length) else { throw CocoaError(.fileReadTooLarge) }
    let box = try await AES.GCM.SealedBox(combined: connection.read(length))
    let edit = try AES.GCM.open(box, using: SymmetricKey(data: derive("save")))
    let count = edit.prefix(4).integer
    guard (1...2_097_152).contains(count), edit.count >= count + 8,
      edit.dropFirst(count + 4).prefix(4).integer == edit.count - count - 8
    else {
      throw CocoaError(.fileReadCorruptFile)
    }
    try Task.checkCancellation()
    let reason = await apply(edit.dropFirst(4).prefix(count), edit.dropFirst(8 + count))
    let reply = try JSONSerialization.data(
      withJSONObject: ["applied": reason == nil, "reason": reason ?? ""] as [String: Any])
    let sealed = try AES.GCM.seal(reply, using: SymmetricKey(data: derive("reply"))).combined!
    var size = UInt32(sealed.count).bigEndian
    try await connection.write(withUnsafeBytes(of: &size) { Data($0) } + sealed)
  }
}

extension Data {
  fileprivate var integer: Int { reduce(0) { ($0 << 8) | Int($1) } }
}

func readPhoneBytes(_ count: Int, receive: (Int) async throws -> Data) async throws -> Data {
  var bytes = Data(capacity: count)
  while bytes.count < count {
    let part = try await receive(min(count - bytes.count, 64 * 1024))
    guard !part.isEmpty else { throw NWError.posix(.ECONNRESET) }
    bytes.append(part)
  }
  return bytes
}

extension NWConnection {
  fileprivate func read(_ count: Int) async throws -> Data {
    try await readPhoneBytes(count) { limit in
      try await withCheckedThrowingContinuation { continuation in
        receive(minimumIncompleteLength: 1, maximumLength: limit) { data, _, _, error in
          if let data, error == nil {
            continuation.resume(returning: data)
          } else {
            continuation.resume(throwing: error ?? NWError.posix(.ECONNRESET))
          }
        }
      }
    }
  }

  fileprivate func write(_ data: Data) async throws {
    try await withCheckedThrowingContinuation { (continuation: CheckedContinuation<Void, Error>) in
      send(
        content: data,
        completion: .contentProcessed { error in
          if let error { continuation.resume(throwing: error) } else { continuation.resume() }
        })
    }
  }
}

@MainActor
private final class PhoneSaves {
  static let key = unsafeBitCast(PhoneSaves.self, to: UnsafeRawPointer.self)
  weak var host: SessionView?
  var task: Task<Void, Never>?

  init(_ host: SessionView, _ pairing: Pairing) {
    self.host = host
    task = Task { [weak self] in
      let tcp = NWProtocolTCP.Options()
      tcp.enableKeepalive = true
      tcp.keepaliveIdle = 10
      // An attempt and the pause after it end within the time that a save waits for the phone.
      tcp.connectionTimeout = 4
      while !Task.isCancelled {
        let connection = NWConnection(
          host: NWEndpoint.Host(pairing.host),
          port: NWEndpoint.Port(rawValue: pairing.port)!, using: NWParameters(tls: nil, tcp: tcp))
        // A refused connection can wait indefinitely for a network path change.
        connection.stateUpdateHandler = { [weak connection] state in
          if case .waiting = state { connection?.cancel() }
        }
        connection.start(queue: .global(qos: .userInitiated))
        do {
          try await withTaskCancellationHandler {
            try await pairing.exchange(connection) { [weak self] plan, sites in
              guard let self else { return "The scene closed." }
              return await self.apply(plan, sites)
            }
          } onCancel: {
            connection.cancel()
          }
          connection.cancel()
        } catch {
          connection.cancel()
          try? await Task.sleep(nanoseconds: 1_000_000_000)
        }
      }
    }
  }

  /// Waits as the Simulator's listener does. A scene that closes meanwhile ends the wait.
  private func settled() async -> SessionView? {
    while !Task.isCancelled, let host {
      host.layoutIfNeeded()
      host.take()
      #if ALERTS
        let moving = host.dialogues.moving
      #else
        let moving = false
      #endif
      if !moving, host.presentationIsSettled { return host }
      try? await Task.sleep(nanoseconds: 10_000_000)
    }
    return nil
  }

  private func apply(_ plan: Data, _ sites: Data) async -> String? {
    guard let host = await settled() else { return "The scene closed." }
    guard let session = host.session, !host.publication.unapplied else {
      return "Wait for the current frame and save again."
    }
    let refused = host.refusedChanges
    let accepted = plan.withUnsafeBytes { bytes in
      sites.withUnsafeBytes { table in
        exact_phone_save(
          session, bytes.bindMemory(to: UInt8.self).baseAddress, bytes.count,
          table.bindMemory(to: UInt8.self).baseAddress, table.count)
      }
    }
    guard accepted else { return host.sessionError() }
    guard await settled() === host, host.session == session, host.refusedChanges == refused,
      host.failure == nil
    else {
      return host.failure?.text ?? "The phone could not present this edit."
    }
    return nil
  }
}

@MainActor func startLiveDevReloader(_ screen: ScreenController) {
  guard let host = screen.sessions.first,
    let file = Bundle.main.url(forResource: "ExactPhone", withExtension: "json"),
    let pairing = try? JSONDecoder().decode(Pairing.self, from: Data(contentsOf: file)),
    pairing.port > 0, pairing.key.count == 32, pairing.identity.count == 16
  else { return }
  objc_setAssociatedObject(
    screen, PhoneSaves.key, PhoneSaves(host, pairing), .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
}

@MainActor func stopLiveDevReloader(_ screen: ScreenController?) {
  guard let screen, let saves = objc_getAssociatedObject(screen, PhoneSaves.key) as? PhoneSaves
  else { return }
  saves.task?.cancel()
  objc_setAssociatedObject(screen, PhoneSaves.key, nil, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
}
