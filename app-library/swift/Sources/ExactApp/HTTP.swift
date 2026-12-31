// HTTP requests executed by Exact on behalf of a call or session (LLP 1279.000 D3).

public enum HTTP {
  public struct Header: Equatable, Sendable {
    public let name: String
    public let value: String

    public init(name: String, value: String) {
      self.name = name
      self.value = value
    }
  }

  public enum Timeout: Equatable, Sendable {
    /// Ends only silence, not a long transfer.
    case idle
    /// No time limit.
    case none
    /// Ends the request after this many milliseconds in all.
    case milliseconds(UInt64)
  }

  public struct Request: @unchecked Sendable {
    public let method: String
    public let url: String
    public let headers: [Header]
    internal let bodyKind: OpenBody
    public let timeout: Timeout
    internal let progressCallback: ((Progress) -> Void)?

    public var body: [UInt8]? {
      if case .bytes(let b) = bodyKind { return b }
      return nil
    }

    public init(
      method: String,
      url: String,
      headers: [Header] = [],
      body: [UInt8]? = nil,
      timeout: Timeout = .idle
    ) {
      self.method = method
      self.url = url
      self.headers = headers
      self.bodyKind = body.map { .bytes($0) } ?? .none
      self.timeout = timeout
      self.progressCallback = nil
    }

    internal init(
      method: String,
      url: String,
      headers: [Header],
      bodyKind: OpenBody,
      timeout: Timeout,
      progressCallback: ((Progress) -> Void)?
    ) {
      self.method = method
      self.url = url
      self.headers = headers
      self.bodyKind = bodyKind
      self.timeout = timeout
      self.progressCallback = progressCallback
    }

    public func header(_ name: String, _ value: String) -> Request {
      var next = headers
      next.append(Header(name: name, value: value))
      return Request(
        method: method, url: url, headers: next, bodyKind: bodyKind, timeout: timeout,
        progressCallback: progressCallback)
    }

    public func bearer(_ token: String) -> Request {
      header("Authorization", "Bearer \(token)")
    }

    public func body(_ body: [UInt8]) -> Request {
      Request(
        method: method, url: url, headers: headers, bodyKind: .bytes(body), timeout: timeout,
        progressCallback: progressCallback)
    }

    public func body(_ body: String) -> Request {
      Request(
        method: method, url: url, headers: headers, bodyKind: .bytes(Array(body.utf8)),
        timeout: timeout, progressCallback: progressCallback)
    }

    /// Streams the request body incrementally from `stream` (full-duplex where the host allows it).
    public func bodyStream(_ stream: BodyStream) -> Request {
      Request(
        method: method, url: url, headers: headers,
        bodyKind: .stream(length: stream.length, state: stream.state),
        timeout: timeout, progressCallback: progressCallback)
    }

    /// Uploads the entire file at `path` directly from storage without copying bytes through Swift.
    public func bodyFile(_ path: String) -> Request {
      Request(
        method: method, url: url, headers: headers,
        bodyKind: .file(path: path, start: 0, length: nil),
        timeout: timeout, progressCallback: progressCallback)
    }

    /// Uploads `[start, start + length)` from `path` directly from storage without copying bytes.
    public func bodyFileRange(_ path: String, start: UInt64, length: UInt64) -> Request {
      Request(
        method: method, url: url, headers: headers,
        bodyKind: .file(path: path, start: start, length: length),
        timeout: timeout, progressCallback: progressCallback)
    }

    /// Registers a foreground upload/download progress callback for `send`, `open`, or `saveToFile`.
    /// Runs strictly on Exact's turn thread, so it may update local or `App` state directly.
    public func onProgress(_ callback: @escaping (Progress) -> Void) -> Request {
      Request(
        method: method, url: url, headers: headers, bodyKind: bodyKind, timeout: timeout,
        progressCallback: callback)
    }

    /// Encodes `value` as strict RFC 8259 JSON without `Codable` and sets `Content-Type` if absent.
    public func json<T: ExactJSONEncodable>(_ value: T) throws -> Request {
      let encoded = try encodeJSON(value)
      var nextHeaders = headers
      if !nextHeaders.contains(where: { asciiCaseInsensitiveEquals($0.name, "content-type") }) {
        nextHeaders.append(Header(name: "Content-Type", value: "application/json"))
      }
      return Request(
        method: method, url: url, headers: nextHeaders, bodyKind: .bytes(encoded),
        timeout: timeout, progressCallback: progressCallback)
    }

    public func timeout(milliseconds: UInt64) -> Request {
      let clamped = max(1, milliseconds)
      return Request(
        method: method, url: url, headers: headers, bodyKind: bodyKind,
        timeout: .milliseconds(clamped), progressCallback: progressCallback)
    }

    public func noTimeout() -> Request {
      Request(
        method: method, url: url, headers: headers, bodyKind: bodyKind, timeout: .none,
        progressCallback: progressCallback)
    }

    /// Sends the request and returns a `StreamReply` as soon as status and headers arrive.
    public func open() async throws -> StreamReply {
      guard let runtime = currentRuntimeOnTurnThread() else {
        throw ExactError.code(
          "E_CONTEXT", "only the code of a source can do this, on the library's thread")
      }
      let (requestId, state) = runtime.httpOpen(
        method: method,
        url: url,
        headers: headers,
        body: bodyKind,
        response: .stream,
        timeout: timeout,
        progress: progressCallback
      )
      let head = try await runtime.httpAwaitHead(requestId: requestId, state: state)
      return StreamReply(
        status: head.status,
        headers: head.headers,
        requestId: requestId,
        state: state,
        shared: runtime.shared
      )
    }

    /// Sends the request and writes a 2xx response body straight to a staged file at `path`.
    public func saveToFile(_ path: String) async throws -> FileReply {
      guard let runtime = currentRuntimeOnTurnThread() else {
        throw ExactError.code(
          "E_CONTEXT", "only the code of a source can do this, on the library's thread")
      }
      let (requestId, state) = runtime.httpOpen(
        method: method,
        url: url,
        headers: headers,
        body: bodyKind,
        response: .file(path: path),
        timeout: timeout,
        progress: progressCallback
      )
      let head = try await runtime.httpAwaitHead(requestId: requestId, state: state)
      let written = try await runtime.httpAwaitFileDone(requestId: requestId, state: state)
      return FileReply(status: head.status, headers: head.headers, bytesWritten: written)
    }

    public func send() async throws -> Reply {
      if progressCallback == nil {
        switch bodyKind {
        case .none:
          return try await HTTP.send(
            method: method, url: url, headers: headers, body: nil, timeout: timeout)
        case .bytes(let data):
          return try await HTTP.send(
            method: method, url: url, headers: headers, body: data, timeout: timeout)
        case .stream, .file:
          break
        }
      }
      let reply = try await open()
      let body = try await reply.bytes()
      return Reply(status: reply.status, headers: reply.headers, body: body)
    }
  }

  public struct Reply: Equatable, Sendable {
    public let status: UInt16
    public let headers: [Header]
    public let body: [UInt8]

    public init(status: UInt16, headers: [Header] = [], body: [UInt8]) {
      self.status = status
      self.headers = headers
      self.body = body
    }

    /// Finds the first header whose name matches without regard to ASCII case.
    public func header(_ name: String) -> String? {
      headers.first { asciiCaseInsensitiveEquals($0.name, name) }?.value
    }

    /// Validates and decodes the body as UTF-8 text.
    public func text() throws -> String {
      guard let decoded = decodeValidUTF8(body) else {
        throw ExactError.code("E_TEXT", "reply body is not valid UTF-8")
      }
      return decoded
    }

    /// Decodes the reply body as strict RFC 8259 JSON without `Codable`, throwing `E_JSON` with
    /// an RFC 6901 pointer path on mismatch.
    public func json<T: ExactJSONDecodable>(_ type: T.Type = T.self) throws -> T {
      try decodeJSON(type, from: body)
    }
  }

  public static func request(_ method: String, _ url: String) -> Request {
    Request(method: method, url: url)
  }

  public static func get(_ url: String) -> Request {
    Request(method: "GET", url: url)
  }

  public static func post(_ url: String) -> Request {
    Request(method: "POST", url: url)
  }

  public static func post(_ url: String, body: [UInt8]) -> Request {
    Request(method: "POST", url: url, body: body)
  }

  public static func post(_ url: String, body: String) -> Request {
    Request(method: "POST", url: url, body: Array(body.utf8))
  }

  public static func put(_ url: String) -> Request {
    Request(method: "PUT", url: url)
  }

  public static func patch(_ url: String) -> Request {
    Request(method: "PATCH", url: url)
  }

  public static func delete(_ url: String) -> Request {
    Request(method: "DELETE", url: url)
  }

  public static func send(
    method: String,
    url: String,
    headers: [Header] = [],
    body: [UInt8]? = nil,
    timeout: Timeout = .idle
  ) async throws -> Reply {
    if let runtime = currentRuntimeOnTurnThread() {
      return try await runtime.send(
        method: method, url: url, headers: headers, body: body, timeout: timeout)
    }
    // On macOS 14 / iOS 16–17, `withThrowingTaskGroup` child tasks start on the global pool
    // without TaskExecutor preference; hop onto `TurnActor` so turn state stays single-threaded.
    if let runtime = CurrentContext.runtime, let turnActor = runtime.serialActor {
      return try await turnActor.send(
        method: method, url: url, headers: headers, body: body, timeout: timeout)
    }
    throw ExactError.code(
      "E_CONTEXT", "only the code of a source can do this, on the library's thread")
  }
}

internal func asciiCaseInsensitiveEquals(_ a: String, _ b: String) -> Bool {
  let lhs = a.utf8
  let rhs = b.utf8
  guard lhs.count == rhs.count else { return false }
  for (l, r) in zip(lhs, rhs) {
    let ll = (l >= 65 && l <= 90) ? l + 32 : l
    let rr = (r >= 65 && r <= 90) ? r + 32 : r
    if ll != rr { return false }
  }
  return true
}
