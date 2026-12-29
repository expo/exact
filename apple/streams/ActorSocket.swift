import Foundation

// A WebSocket of `dataActor`. The worker checked the address against the app's `net.websocket`
// grants. Each message waits for the actor's turn, so the engine and the main thread hear nothing.
// Links.swift has an empty installer in an app that opens none.
func installIbexSockets(_ worker: UnsafeMutableRawPointer) {
  exact_actor_socket_install(
    worker,
    { head, count, out, event in
      let text = String(decoding: UnsafeBufferPointer(start: head, count: count), as: UTF8.self)
      let socket = ActorSocket(out, event!)
      socket.queue.addOperation { socket.open(text.components(separatedBy: "\n")) }
      return Unmanaged.passRetained(socket).toOpaque()
    },
    { handle, kind, code, bytes, count in
      let handle = Unmanaged<ActorSocket>.fromOpaque(handle!)
      if kind == 4 { return handle.release() }
      let data = Data(UnsafeBufferPointer(start: bytes, count: count))
      let socket = handle.takeUnretainedValue()
      socket.queue.addOperation {
        switch kind {
        case 0: socket.send(.string(String(decoding: data, as: UTF8.self)), count)
        case 1: socket.send(.data(data), count)
        case 2: socket.receive()
        default: socket.close(Int(code), data)
        }
      }
    })
}

/// Everything after `init` runs on `queue`, where the session also calls its delegate and the
/// completion handlers. The session keeps the socket until the task completes.
/// https://developer.apple.com/documentation/foundation/urlsession/init(configuration:delegate:delegatequeue:)
private final class ActorSocket: NSObject, URLSessionWebSocketDelegate, @unchecked Sendable {
  typealias Event =
    @convention(c) (UnsafeRawPointer?, UInt8, UInt16, UnsafePointer<UInt8>?, Int) -> Void
  let queue = OperationQueue()
  private let out: UnsafeRawPointer?
  private let event: Event
  private var task: URLSessionWebSocketTask?
  private var protocols: [String] = []
  private var sending = 0, opened = false, ended = false
  /// What the app asked for, and then what the server answered.
  private var closing: (code: Int, reason: Data)?

  init(_ out: UnsafeRawPointer?, _ event: @escaping Event) {
    (self.out, self.event) = (out, event)
    queue.maxConcurrentOperationCount = 1
  }

  deinit { event(out, 6, 0, nil, 0) }

  private func tell(_ kind: UInt8, _ code: Int = 0, _ data: Data = Data()) {
    guard !ended else { return }
    ended = kind >= 4
    data.withUnsafeBytes {
      event(
        out, kind, UInt16(clamping: code), $0.bindMemory(to: UInt8.self).baseAddress, $0.count)
    }
  }

  private func fail(_ why: String) {
    tell(5, 0, Data(why.utf8))
    task?.cancel()
  }

  func open(_ head: [String]) {
    guard let url = URL(string: head[0]) else { return fail("The address is not a URL") }
    protocols = Array(head.dropFirst())
    let configuration = URLSessionConfiguration.ephemeral
    configuration.httpCookieStorage = nil
    configuration.urlCache = nil
    configuration.urlCredentialStorage = nil
    // Foundation's own limit would end a quiet socket.
    var request = URLRequest(
      url: url, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 604_800)
    if !protocols.isEmpty {
      request.setValue(
        protocols.joined(separator: ", "), forHTTPHeaderField: "Sec-WebSocket-Protocol")
    }
    let session = URLSession(configuration: configuration, delegate: self, delegateQueue: queue)
    let task = session.webSocketTask(with: request)
    task.maximumMessageSize = 1 << 20
    self.task = task
    task.resume()
    session.finishTasksAndInvalidate()
    // A browser also gives up on a server that never answers the handshake.
    after(30) { if !$0.opened { $0.fail("The server did not answer") } }
  }

  private func after(_ seconds: Double, _ run: @escaping @Sendable (ActorSocket) -> Void) {
    DispatchQueue.global().asyncAfter(deadline: .now() + seconds) { [weak self] in
      self?.queue.addOperation { [weak self] in if let self, !ended { run(self) } }
    }
  }

  func send(_ message: URLSessionWebSocketTask.Message, _ count: Int) {
    sending += 1
    task?.send(message) { [self] error in
      sending -= 1
      // Only the length matters: so many bytes left `bufferedAmount`.
      if error == nil, !ended { event(out, 3, 0, nil, count) }
      finish()
    }
  }

  func receive() {
    task?.receive { [self] result in
      switch result {
      case .success(.string(let text)): tell(1, 0, Data(text.utf8))
      case .success(.data(let data)): tell(2, 0, data)
      case .success: fail("Unknown WebSocket message")
      case .failure(let error as NSError):
        // The task completes after any other failure, with the reason.
        guard error.domain == NSPOSIXErrorDomain, error.code == Int(EMSGSIZE) else { return }
        tell(5, 0, Data("A message exceeds 1 MiB".utf8))
        task?.cancel(with: .messageTooBig, reason: nil)
      }
    }
  }

  func close(_ code: Int, _ reason: Data) {
    closing = (code, reason)
    guard opened else { return fail("The WebSocket closed before it opened") }
    finish()
    // The server may never answer. The end is then the one that the app asked for.
    after(10) { $0.task?.cancel() }
  }

  /// Close after the messages before it have left.
  private func finish() {
    guard let closing, sending == 0, opened, let task, task.closeCode == .invalid else { return }
    let code = URLSessionWebSocketTask.CloseCode(rawValue: closing.code) ?? .normalClosure
    task.cancel(with: code, reason: closing.reason)
  }

  func urlSession(
    _: URLSession, webSocketTask _: URLSessionWebSocketTask, didOpenWithProtocol accepted: String?
  ) {
    // A browser also fails a connection whose server takes none of the subprotocols.
    guard protocols.isEmpty ? (accepted ?? "").isEmpty : protocols.contains(accepted ?? "") else {
      return fail("The server did not accept the WebSocket subprotocol")
    }
    opened = true
    tell(0, 0, Data((accepted ?? "").utf8))
    // The actor asks for one more after each, so at most eight messages wait for it.
    for _ in 0..<8 { receive() }
  }

  func urlSession(
    _: URLSession, webSocketTask _: URLSessionWebSocketTask,
    didCloseWith code: URLSessionWebSocketTask.CloseCode, reason: Data?
  ) { closing = (code.rawValue, reason ?? Data()) }

  func urlSession(
    _: URLSession, task _: URLSessionTask, willPerformHTTPRedirection _: HTTPURLResponse,
    newRequest _: URLRequest, completionHandler: @escaping (URLRequest?) -> Void
  ) { completionHandler(nil) }

  func urlSession(_: URLSession, task _: URLSessionTask, didCompleteWithError error: Error?) {
    if let closing, opened {
      tell(4, closing.code, closing.reason)
    } else {
      fail(error?.localizedDescription ?? "The connection ended")
    }
  }
}
