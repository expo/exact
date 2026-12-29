// HTTP requests executed by Exact on behalf of a call (LLP 1279.000 D3).

public enum HTTP {
  public struct Request: Sendable {
    public let method: String
    public let url: String
    public let body: [UInt8]?

    public init(method: String, url: String, body: [UInt8]? = nil) {
      self.method = method
      self.url = url
      self.body = body
    }

    public func send() async throws -> Reply {
      try await HTTP.send(method: method, url: url, body: body)
    }
  }

  public struct Reply: Equatable, Sendable {
    public let status: UInt16
    public let body: [UInt8]

    public init(status: UInt16, body: [UInt8]) {
      self.status = status
      self.body = body
    }
  }

  public static func get(_ url: String) -> Request {
    Request(method: "GET", url: url, body: nil)
  }

  public static func post(_ url: String, body: [UInt8]) -> Request {
    Request(method: "POST", url: url, body: body)
  }

  public static func post(_ url: String, body: String) -> Request {
    Request(method: "POST", url: url, body: Array(body.utf8))
  }

  public static func send(method: String, url: String, body: [UInt8]? = nil) async throws -> Reply {
    guard let runtime = currentRuntimeOnTurnThread() else {
      throw ExactError.code(
        "E_CONTEXT", "only the code of a source can do this, on the library's thread")
    }
    return try await runtime.send(method: method, url: url, body: body)
  }
}
