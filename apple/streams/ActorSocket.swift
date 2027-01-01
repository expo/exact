import Foundation
import Network
import Security

// A WebSocket of `dataActor`. The worker checked every address against the app's `net.websocket`
// grants. Each message waits for the actor's turn, so the engine and the main thread hear nothing.
// Links.swift has an empty installer in an app that opens none.
func installIbexSockets(_ worker: UnsafeMutableRawPointer) {
  exact_actor_socket_install(
    worker,
    { head, count, out, event in
      let text = String(decoding: UnsafeBufferPointer(start: head, count: count), as: UTF8.self)
      let socket = ActorSocket(out, event!)
      let head = text.components(separatedBy: "\0")
      socket.queue.async {
        socket.open(
          head[0].components(separatedBy: "\n"), authorization: head.count == 2 ? head[1] : nil)
      }
      return Unmanaged.passRetained(socket).toOpaque()
    },
    { handle, kind, code, bytes, count in
      let handle = Unmanaged<ActorSocket>.fromOpaque(handle!)
      if kind == 4 { return handle.release() }
      let data = Data(UnsafeBufferPointer(start: bytes, count: count))
      let socket = handle.takeUnretainedValue()
      socket.queue.async {
        switch kind {
        case 0: socket.send(.text, data)
        case 1: socket.send(.binary, data)
        case 2: socket.receive()
        default: socket.close(code, data)
        }
      }
    })
}

/// Hold the WebSocket upgrade until the socket queue selects one connection.
/// A losing connection never sends the upgrade or its Authorization header.
private final class BeforeUpgrade: NWProtocolFramerImplementation {
  static let label = "exact.actor.connect"
  typealias Connected = (NWProtocolFramer.Instance) -> Void

  required init(framer: NWProtocolFramer.Instance) {}

  func start(framer: NWProtocolFramer.Instance) -> NWProtocolFramer.StartResult {
    framer.passThroughInput()
    framer.passThroughOutput()
    if let connected = framer.options["connected"] as? Connected {
      connected(framer)
    } else {
      framer.markFailed(error: .posix(.EINVAL))
    }
    return .willMarkReady
  }

  func handleInput(framer: NWProtocolFramer.Instance) -> Int { 0 }
  func handleOutput(
    framer: NWProtocolFramer.Instance, message: NWProtocolFramer.Message, messageLength: Int,
    isComplete: Bool
  ) {}
  func wakeup(framer: NWProtocolFramer.Instance) {}
  func stop(framer: NWProtocolFramer.Instance) -> Bool { true }
  func cleanup(framer: NWProtocolFramer.Instance) {}
}

/// All commands and callbacks run on the same serial queue. A local close on a URLSession task
/// completes even without a reply. Network delivers the peer's close frame as a message.
/// https://developer.apple.com/documentation/network/nwprotocolwebsocket/metadata
private final class ActorSocket: @unchecked Sendable {
  typealias Event =
    @convention(c) (UnsafeRawPointer?, UInt8, UInt16, UnsafePointer<UInt8>?, Int) -> Void
  let queue = DispatchQueue(label: "exact.actor.socket")
  private let out: UnsafeRawPointer?
  private let event: Event
  private var connection: NWConnection?
  private var attempts: [Int: NWConnection] = [:]
  private var next: (after: Int, dial: () -> Void)?
  private var bearer: Data?
  private enum State { case connecting, open, closing, ended }
  private var state = State.connecting

  init(_ out: UnsafeRawPointer?, _ event: @escaping Event) {
    (self.out, self.event) = (out, event)
  }

  deinit { event(out, 6, 0, nil, 0) }

  private func tell(_ kind: UInt8, _ code: UInt16 = 0, _ data: Data = Data()) {
    guard state != .ended else { return }
    if let bearer, data.range(of: bearer) != nil {
      self.bearer = nil
      return fail("The server returned a credential")
    }
    if kind >= 4 {
      state = .ended
      stopAttempts()
      connection?.cancel()
      connection = nil
    }
    data.withUnsafeBytes {
      event(out, kind, code, $0.bindMemory(to: UInt8.self).baseAddress, $0.count)
    }
  }

  private func fail(_ why: String) {
    tell(5, 0, Data(why.utf8))
  }

  private func stopAttempts() {
    next = nil
    for attempt in attempts.values { attempt.cancel() }
    attempts = [:]
  }

  func open(_ head: [String], authorization: String?) {
    guard head.count >= 2, let original = URLComponents(string: head[0]),
      let host = original.url?.host, let scheme = original.scheme?.lowercased(),
      scheme == "ws" || scheme == "wss"
    else { return fail("The address is not a URL") }
    let protocols = Array(head.dropFirst(2))
    // Only numeric endpoints reach Network. The upgrade and TLS keep the original name.
    var urls: [URL] = []
    for peer in head[1].components(separatedBy: ",") {
      guard var target = URLComponents(string: "\(scheme)://\(peer)")
      else { return fail("The address is not a URL") }
      target.percentEncodedPath = original.percentEncodedPath
      target.percentEncodedQuery = original.percentEncodedQuery
      guard let url = target.url else { return fail("The address is not a URL") }
      urls.append(url)
    }
    let options = NWProtocolWebSocket.Options()
    options.autoReplyPing = true
    options.maximumMessageSize = 1 << 20
    options.setSubprotocols(protocols)
    let name = host.trimmingCharacters(in: CharacterSet(charactersIn: "[]"))
    let authority = name.contains(":") ? "[\(name)]" : name
    var headers = [("Host", authority + (original.port.map { ":\($0)" } ?? ""))]
    if let authorization {
      bearer = Data(authorization.dropFirst("Bearer ".count).utf8)
      headers.append(("Authorization", authorization))
    }
    options.setAdditionalHeaders(headers)
    let parameters: NWParameters
    if scheme == "wss" {
      let tls = NWProtocolTLS.Options()
      name.withCString { sec_protocol_options_set_tls_server_name(tls.securityProtocolOptions, $0) }
      parameters = NWParameters(tls: tls)
    } else {
      parameters = .tcp
    }
    parameters.defaultProtocolStack.applicationProtocols.insert(options, at: 0)
    dial(urls[...], parameters, protocols)
    queue.asyncAfter(deadline: .now() + 30) { [weak self] in
      if self?.state == .connecting { self?.fail("The server did not answer") }
    }
  }

  // A refusal can bring the next attempt forward. The old timer then finds
  // a different index, or no more addresses.
  private func schedule(after index: Int, delay: Int) {
    queue.asyncAfter(deadline: .now() + .milliseconds(delay)) { [weak self] in
      guard let self, let next = self.next, next.after == index else { return }
      self.next = nil
      next.dial()
    }
  }

  private func dial(_ urls: ArraySlice<URL>, _ base: NWParameters, _ protocols: [String]) {
    let index = urls.startIndex
    let racing = index > 0 || urls.count > 1
    let parameters = racing ? base.copy() : base
    if racing {
      let gate = NWProtocolFramer.Options(definition: .init(implementation: BeforeUpgrade.self))
      let connected: BeforeUpgrade.Connected = { [weak self] framer in
        self?.queue.async { [weak self] in
          guard let self, let winner = self.attempts.removeValue(forKey: index) else { return }
          self.connection = winner
          self.stopAttempts()
          framer.async { framer.markReady() }
        }
      }
      gate["connected"] = connected
      parameters.defaultProtocolStack.applicationProtocols.insert(gate, at: 1)
    }
    let socket = NWConnection(to: .url(urls[index]), using: parameters)
    if racing {
      attempts[index] = socket
    } else {
      connection = socket
    }
    if urls.count > 1 {
      next = (index, { [weak self] in self?.dial(urls.dropFirst(), base, protocols) })
      schedule(after: index, delay: 250)
    }
    socket.stateUpdateHandler = { [self, weak socket] status in
      guard let socket else { return }
      if connection !== socket {
        guard attempts[index] != nil else { return }
        switch status {
        case .failed(let error), .waiting(let error):
          attempts.removeValue(forKey: index)?.cancel()
          if let next {
            schedule(after: next.after, delay: 10)
          } else if attempts.isEmpty {
            fail(error.localizedDescription)
          }
        default: break
        }
        return
      }
      switch status {
      case .ready:
        guard state == .connecting else { return }
        let metadata = connection?.metadata(definition: NWProtocolWebSocket.definition)
        let accepted = (metadata as? NWProtocolWebSocket.Metadata)?.selectedSubprotocol ?? ""
        guard protocols.isEmpty ? accepted.isEmpty : protocols.contains(accepted) else {
          return fail("The server did not accept the WebSocket subprotocol")
        }
        state = .open
        tell(0, 0, Data(accepted.utf8))
        // The actor asks for one more after each, so at most eight messages wait for it.
        for _ in 0..<8 { receive() }
      case .failed(let error):
        // Once open, reads carry the end. A failure can precede a buffered close frame.
        if state == .connecting { fail(error.localizedDescription) }
      case .waiting(let error): fail(error.localizedDescription)
      default: break
      }
    }
    socket.start(queue: queue)
  }

  func send(_ opcode: NWProtocolWebSocket.Opcode, _ data: Data, code: UInt16 = 0) {
    guard state == .open else { return }
    let metadata = NWProtocolWebSocket.Metadata(opcode: opcode)
    if opcode == .close {
      guard let close = try? NWProtocolWebSocket.CloseCode(rawValue: code) else {
        return fail("Invalid WebSocket close code \(code)")
      }
      metadata.closeCode = close
      state = .closing
    }
    let context = NWConnection.ContentContext(identifier: "message", metadata: [metadata])
    connection?.send(
      content: data, contentContext: context, isComplete: true,
      completion: .contentProcessed { [self, count = data.count] error in
        if let error { return fail(error.localizedDescription) }
        if opcode != .close, state != .ended { event(out, 3, 0, nil, count) }
      })
  }

  func receive(forClose: Bool = false) {
    connection?.receiveMessage { [self] data, context, _, error in
      let metadata = context?.protocolMetadata(definition: NWProtocolWebSocket.definition)
      guard let frame = metadata as? NWProtocolWebSocket.Metadata else {
        return fail(error?.localizedDescription ?? "The connection ended")
      }
      if forClose && frame.opcode != .close { return receive(forClose: true) }
      let bytes = data ?? Data()
      switch frame.opcode {
      case .close:
        switch frame.closeCode {
        case .protocolCode(let code): tell(4, code.rawValue, bytes)
        case .applicationCode(let code), .privateCode(let code): tell(4, code, bytes)
        @unknown default: fail("Unknown WebSocket close code")
        }
      case .text: tell(1, 0, bytes)
      case .binary: tell(2, 0, bytes)
      case .ping, .pong: if state == .open { receive() }
      default: fail("Unknown WebSocket message")
      }
    }
  }

  func close(_ code: UInt16, _ reason: Data) {
    guard state == .open else { return fail("The WebSocket closed before it opened") }
    send(.close, reason, code: code)
    // All eight reads may already have delivered messages. Only a size refusal has
    // already failed in the guest and needs no reply.
    if code != 1009 { receive(forClose: true) }
    queue.asyncAfter(deadline: .now() + 10) { [weak self] in
      self?.fail("The server did not answer the WebSocket close")
    }
  }
}
