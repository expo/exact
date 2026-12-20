import Foundation

// The app's `exact:http` requests, after the carrier checked them against the app's
// grants. URLSession applies App Transport Security and the system TLS stack. The
// carrier follows redirects itself, re-checking each hop, so this sender refuses them.
private final class HttpSender {
  static let timeout: TimeInterval = 30

  private final class NoRedirects: NSObject, URLSessionTaskDelegate {
    func urlSession(
      _ session: URLSession, task: URLSessionTask,
      willPerformHTTPRedirection response: HTTPURLResponse, newRequest request: URLRequest,
      completionHandler: @escaping (URLRequest?) -> Void
    ) { completionHandler(nil) }
  }

  private let session: URLSession = {
    let config = URLSessionConfiguration.ephemeral
    config.timeoutIntervalForRequest = HttpSender.timeout
    config.httpCookieStorage = nil
    config.urlCache = nil
    config.urlCredentialStorage = nil
    return URLSession(configuration: config, delegate: NoRedirects(), delegateQueue: nil)
  }()

  deinit { session.invalidateAndCancel() }

  /// Runs on the app worker and blocks only that thread until the task ends or times out.
  func perform(head: [String], body: Data) -> (UInt16, [(String, String)], Data) {
    precondition(!Thread.isMainThread, "exact:http must not block the main thread")
    guard head.count >= 2, head.count % 2 == 0, let url = URL(string: head[0]) else {
      return (0, [], Data("malformed request".utf8))
    }
    var request = URLRequest(url: url)
    request.httpMethod = head[1]
    for i in stride(from: 2, to: head.count, by: 2) {
      request.addValue(head[i + 1], forHTTPHeaderField: head[i])
    }
    if !body.isEmpty { request.httpBody = body }
    let done = DispatchSemaphore(value: 0)
    var result: (UInt16, [(String, String)], Data) = (0, [], Data("no response".utf8))
    let task = session.dataTask(with: request) { data, response, error in
      if error == nil, let http = response as? HTTPURLResponse {
        let headers = http.allHeaderFields.compactMap { key, value -> (String, String)? in
          guard let k = key as? String, let v = value as? String else { return nil }
          return (k.lowercased(), v)
        }
        result = (UInt16(clamping: http.statusCode), headers, data ?? Data())
      } else {
        result = (0, [], Data((error?.localizedDescription ?? "no response").utf8))
      }
      done.signal()
    }
    task.resume()
    if done.wait(timeout: .now() + Self.timeout + 5) == .timedOut {
      task.cancel()
      return (0, [], Data("request timed out".utf8))
    }
    return result
  }
}

func installIbexHTTP(_ worker: UnsafeMutableRawPointer) -> Bool {
  exact_http_sender_install(
    worker, { Unmanaged.passRetained(HttpSender()).toOpaque() },
    { context, head, headLen, body, bodyLen, out, deliver in
      guard let context else { return }
      let sender = Unmanaged<HttpSender>.fromOpaque(context).takeUnretainedValue()
      let headText =
        head.map { String(decoding: UnsafeBufferPointer(start: $0, count: headLen), as: UTF8.self) }
        ?? ""
      let bodyData = body.map { Data(bytes: $0, count: bodyLen) } ?? Data()
      let (status, headers, data) = sender.perform(
        head: headText.components(separatedBy: "\n"), body: bodyData)
      let headerText = Data(headers.flatMap { [$0.0, $0.1] }.joined(separator: "\n").utf8)
      headerText.withUnsafeBytes { h in
        data.withUnsafeBytes { b in
          deliver?(
            out, status, h.bindMemory(to: UInt8.self).baseAddress, h.count,
            b.bindMemory(to: UInt8.self).baseAddress, b.count)
        }
      }
    },
    { context in
      if let context { Unmanaged<HttpSender>.fromOpaque(context).release() }
    })
}
