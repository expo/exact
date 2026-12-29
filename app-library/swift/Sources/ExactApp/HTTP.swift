// HTTP requests executed by Exact on behalf of a call (LLP 1279.000 D3).

public enum HTTP {
  public struct Header: Equatable, Sendable {
    public let name: String
    public let value: String

    public init(name: String, value: String) {
      self.name = name
      self.value = value
    }
  }

  public struct Request: Equatable, Sendable {
    public let method: String
    public let url: String
    public let headers: [Header]
    public let body: [UInt8]?

    public init(method: String, url: String, headers: [Header] = [], body: [UInt8]? = nil) {
      self.method = method
      self.url = url
      self.headers = headers
      self.body = body
    }

    public func header(_ name: String, _ value: String) -> Request {
      var next = headers
      next.append(Header(name: name, value: value))
      return Request(method: method, url: url, headers: next, body: body)
    }

    public func body(_ body: [UInt8]) -> Request {
      Request(method: method, url: url, headers: headers, body: body)
    }

    public func body(_ body: String) -> Request {
      Request(method: method, url: url, headers: headers, body: Array(body.utf8))
    }

    public func send() async throws -> Reply {
      try await HTTP.send(method: method, url: url, headers: headers, body: body)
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
  }

  public static func request(_ method: String, _ url: String) -> Request {
    Request(method: method, url: url)
  }

  public static func get(_ url: String) -> Request {
    Request(method: "GET", url: url)
  }

  public static func post(_ url: String, body: [UInt8]) -> Request {
    Request(method: "POST", url: url, body: body)
  }

  public static func post(_ url: String, body: String) -> Request {
    Request(method: "POST", url: url, body: Array(body.utf8))
  }

  public static func send(
    method: String, url: String, headers: [Header] = [], body: [UInt8]? = nil
  ) async throws -> Reply {
    guard #available(macOS 15.0, iOS 18.0, *), let runtime = currentRuntimeOnTurnThread() else {
      throw ExactError.code(
        "E_CONTEXT", "only the code of a source can do this, on the library's thread")
    }
    return try await runtime.send(method: method, url: url, headers: headers, body: body)
  }
}

private func asciiCaseInsensitiveEquals(_ a: String, _ b: String) -> Bool {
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
