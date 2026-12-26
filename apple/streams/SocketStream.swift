import Foundation

func webSocket(_ owner: EventStreams, _ id: UInt64, _ idle: Duration) -> StreamConnection? {
  SocketStream(owner, id, idle)
}

/// One connection of a WebSocket source (LLP 1016.000 D10). The engine reads one message at a
/// time, and the task keeps those after it, also when the server has closed.
private final class SocketStream: NSObject, StreamConnection, URLSessionWebSocketDelegate {
  private weak var owner: EventStreams?
  private let id: UInt64, idle: Duration
  private var task: URLSessionWebSocketTask?
  private var heard = ContinuousClock.now
  private var reading = false, opened = false
  /// The sign of life after which the last ping left.
  private var asked: ContinuousClock.Instant?

  init(_ owner: EventStreams, _ id: UInt64, _ idle: Duration) {
    (self.owner, self.id, self.idle) = (owner, id, idle)
  }

  func open(_ client: URLSession, _ request: URLRequest) {
    let task = client.webSocketTask(with: request)
    task.delegate = self
    task.maximumMessageSize = 65_536
    self.task = task
    heard = .now
    watch()
    task.resume()
  }

  func cancel() {
    owner = nil
    task?.cancel(with: .normalClosure, reason: nil)
  }

  func send(_ text: String) {
    task?.send(.string(text)) { [weak self] error in
      guard let self else { return }
      owner?.send(id, .sent, error == nil ? 1 : 0, Data())
    }
  }

  func read() {
    (reading, heard) = (false, .now)
    receive()
  }

  private func receive() {
    task?.receive { [weak self] result in
      guard let self else { return }
      switch result {
      case .success(.string(let text)):
        reading = true
        owner?.send(id, .message, 0, Data(text.utf8))
      case .success:
        owner?.end(id, .refused, "Binary WebSocket message")
      case .failure(let error as NSError):
        // The task completes after any other failure, with the reason.
        guard error.domain == NSPOSIXErrorDomain, error.code == Int(EMSGSIZE) else { return }
        owner?.end(id, .refused, "Event exceeds 64 KiB")
      }
    }
  }

  /// One timer follows the last sign of life. The clocks also count while the device sleeps.
  /// Half the limit without one asks the server for a pong.
  private func watch() {
    guard owner != nil else { return }
    let quiet = .now - heard
    if quiet >= idle, !reading {
      owner?.end(id, .idle)
      return
    }
    if opened, asked != heard, quiet >= idle / 2 { ping() }
    let next = quiet < idle / 2 ? idle / 2 : idle
    let seconds = max(next - quiet, .milliseconds(20)) / .seconds(1)
    DispatchQueue.main.asyncAfter(wallDeadline: .now() + seconds) { [weak self] in self?.watch() }
  }

  private func ping() {
    asked = heard
    task?.sendPing { [weak self] error in
      if error == nil { self?.heard = .now }
    }
  }

  func urlSession(
    _: URLSession, webSocketTask task: URLSessionWebSocketTask,
    didOpenWithProtocol accepted: String?
  ) {
    // A browser also fails a connection whose server does not take the subprotocol.
    let asked = task.originalRequest?.value(forHTTPHeaderField: "Sec-WebSocket-Protocol")
    guard asked == accepted else {
      owner?.end(id, .failed, "The server did not accept the WebSocket subprotocol")
      return
    }
    (heard, opened) = (.now, true)
    owner?.send(id, .open, 101, Data())
    receive()
  }

  func urlSession(
    _: URLSession, task: URLSessionTask, willPerformHTTPRedirection _: HTTPURLResponse,
    newRequest _: URLRequest, completionHandler: @escaping (URLRequest?) -> Void
  ) { completionHandler(nil) }

  func urlSession(_: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
    let code = self.task?.closeCode.rawValue ?? 0
    // The system closes the sockets of a suspended app, which can be why no message came.
    if .now - heard >= idle {
      owner?.end(id, .idle)
    } else if let error {
      owner?.end(id, .failed, error.localizedDescription)
    } else if code == 1000 {
      owner?.end(id, .closed)
    } else {
      owner?.end(id, .failed, "WebSocket closed: \(code)")
    }
  }
}
