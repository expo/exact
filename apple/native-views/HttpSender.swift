import Foundation

// One `exact:http` hop, after the carrier checked it against the app's grants. URLSession
// applies App Transport Security and the system TLS stack. The carrier follows redirects
// itself, re-checking each hop, so a hop refuses them. Each hop has its own session, whose
// SOCKS5 relay (`url_session.rs`) connects to the address the carrier checked.
private final class HttpHop: NSObject, URLSessionDataDelegate, @unchecked Sendable {
  typealias Event =
    @convention(c) (UnsafeRawPointer?, UInt8, UInt16, UnsafePointer<UInt8>?, Int)
    -> Bool
  private let out: UnsafeRawPointer?
  private let event: Event
  private var task: URLSessionDataTask?

  init(out: UnsafeRawPointer?, event: @escaping Event) {
    self.out = out
    self.event = event
  }

  private func send(_ kind: UInt8, _ status: UInt16 = 0, _ data: Data = Data()) -> Bool {
    data.withUnsafeBytes {
      event(out, kind, status, $0.bindMemory(to: UInt8.self).baseAddress, $0.count)
    }
  }

  /// Starts the hop, or reports its error and returns false.
  func start(head: [String], body: Data) -> Bool {
    guard head.count >= 3, head.count % 2 == 1, let url = URL(string: head[0]),
      let port = Int(head[2])
    else {
      _ = send(3, 0, Data("malformed request".utf8))
      return false
    }
    let config = URLSessionConfiguration.ephemeral
    config.timeoutIntervalForRequest = 30
    config.timeoutIntervalForResource = 35
    config.httpCookieStorage = nil
    config.urlCache = nil
    config.urlCredentialStorage = nil
    if port != 0 {
      config.connectionProxyDictionary = [
        "SOCKSEnable": 1, "SOCKSProxy": "127.0.0.1", "SOCKSPort": port,
      ]
    }
    var request = URLRequest(url: url)
    request.httpMethod = head[1]
    for i in stride(from: 3, to: head.count, by: 2) {
      request.setValue(head[i + 1], forHTTPHeaderField: head[i])
    }
    if !body.isEmpty { request.httpBody = body }
    let session = URLSession(configuration: config, delegate: self, delegateQueue: nil)
    task = session.dataTask(with: request)
    task?.resume()
    // The session keeps this delegate until the task completes.
    session.finishTasksAndInvalidate()
    return true
  }

  func cancel() { task?.cancel() }

  func urlSession(
    _ session: URLSession, task: URLSessionTask,
    willPerformHTTPRedirection response: HTTPURLResponse, newRequest request: URLRequest,
    completionHandler: @escaping (URLRequest?) -> Void
  ) { completionHandler(nil) }

  func urlSession(
    _ session: URLSession, dataTask: URLSessionDataTask, didReceive response: URLResponse,
    completionHandler: @escaping (URLSession.ResponseDisposition) -> Void
  ) {
    guard let http = response as? HTTPURLResponse else { return completionHandler(.cancel) }
    let headers = http.allHeaderFields.compactMap { key, value -> [String]? in
      guard let k = key as? String, let v = value as? String else { return nil }
      return [k.lowercased(), v]
    }
    let text = Data(headers.joined().joined(separator: "\n").utf8)
    completionHandler(send(0, UInt16(clamping: http.statusCode), text) ? .allow : .cancel)
  }

  /// Blocks while the carrier holds unread chunks, so the server waits on TCP.
  func urlSession(_ session: URLSession, dataTask: URLSessionDataTask, didReceive data: Data) {
    if !send(1, 0, data) { dataTask.cancel() }
  }

  func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
    if let error { _ = send(3, 0, Data(error.localizedDescription.utf8)) } else { _ = send(2) }
  }
}

func installIbexHTTP(_ worker: UnsafeMutableRawPointer) -> Bool {
  exact_http_sender_install(
    worker,
    { head, headLen, body, bodyLen, out, event in
      let headText = head.map {
        String(decoding: UnsafeBufferPointer(start: $0, count: headLen), as: UTF8.self)
      }
      let hop = HttpHop(out: out, event: event!)
      guard
        hop.start(
          head: (headText ?? "").components(separatedBy: "\n"),
          body: body.map { Data(bytes: $0, count: bodyLen) } ?? Data())
      else { return nil }
      return Unmanaged.passRetained(hop).toOpaque()
    },
    { hop in
      guard let hop else { return }
      let unmanaged = Unmanaged<HttpHop>.fromOpaque(hop)
      unmanaged.takeUnretainedValue().cancel()
      unmanaged.release()
    })
}
