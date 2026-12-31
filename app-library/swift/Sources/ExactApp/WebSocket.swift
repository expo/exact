// Library-owned WebSockets under `net.websocket` grants (LLP 1279 step 5b).
//
// A socket belongs to the library opening rather than to the call that opened it, imposes no
// fixed count limit, and pauses reading from the network when the reader is slower than the peer.

import CExactLibrary

/// An open WebSocket owned by the library opening. Can be stored in app state and outlive the
/// call that opened it; dropping the last handle closes the socket cleanly.
public final class Socket: AsyncSequence, @unchecked Sendable {
  public typealias Element = Message

  /// A WebSocket message or control frame.
  public enum Message: Equatable, Sendable {
    case text(String)
    case binary([UInt8])
    case ping([UInt8])
    case pong([UInt8])
  }

  /// Closing status reported when a WebSocket closes.
  public struct CloseInfo: Equatable, Sendable {
    public let code: UInt16
    public let reason: String
    public let clean: Bool

    public init(code: UInt16, reason: String, clean: Bool) {
      self.code = code
      self.reason = reason
      self.clean = clean
    }
  }

  /// Why a WebSocket operation failed.
  public struct Error: Swift.Error, ExactFailError, Equatable, Sendable, CustomStringConvertible {
    public let kind: HTTP.ErrorKind
    public let code: String
    public let status: UInt16?
    public let headers: [HTTP.Header]
    public let message: String

    internal var exactCode: String { code }
    internal var exactMessage: String { message }
    public var description: String { message }

    public init(
      kind: HTTP.ErrorKind,
      message: String,
      status: UInt16? = nil,
      headers: [HTTP.Header] = []
    ) {
      self.kind = kind
      switch kind {
      case .timeout: self.code = "E_TIMEOUT"
      case .refusedByGrant: self.code = "E_DENIED"
      case .cancelled: self.code = "E_CANCELLED"
      case .invalidInput: self.code = "E_INVALID"
      case .protocol: self.code = "E_PROTOCOL"
      default: self.code = "E_SOCKET"
      }
      self.status = status
      self.headers = headers
      self.message = message
    }

    internal static func fromWire(
      kindCode: UInt8,
      message: String,
      status: UInt16?,
      headers: [HTTP.Header]
    ) -> Error {
      let kind: HTTP.ErrorKind = status != nil ? .httpStatus : HTTP.ErrorKind(wire: kindCode)
      return Error(kind: kind, message: message, status: status, headers: headers)
    }

    /// Case-insensitive lookup of the first refused-handshake header matching `name`.
    public func header(_ name: String) -> String? {
      headers.first { asciiCaseInsensitiveEquals($0.name, name) }?.value
    }
  }

  /// Builder for opening an outbound WebSocket (`try await Socket.connect(url).open()`).
  public struct Connect: Sendable {
    internal let url: String
    internal var headers: [HTTP.Header] = []
    internal var protocols: [String] = []

    public init(url: String) {
      self.url = url
    }

    public func header(_ name: String, _ value: String) -> Connect {
      var copy = self
      copy.headers.append(HTTP.Header(name: name, value: value))
      return copy
    }

    public func bearer(_ token: String) -> Connect {
      header("Authorization", "Bearer \(token)")
    }

    public func `protocol`(_ proto: String) -> Connect {
      var copy = self
      copy.protocols.append(proto)
      return copy
    }

    public func protocols(_ protos: [String]) -> Connect {
      var copy = self
      copy.protocols.append(contentsOf: protos)
      return copy
    }

    /// Opens the WebSocket connection and awaits the server handshake.
    public func open() async throws -> Socket {
      guard let runtime = currentRuntimeOnTurnThread() else {
        throw ExactError.code(
          "E_CONTEXT", "only the code of a source can do this, on the library's thread")
      }
      let (socketId, state) = runtime.wsConnect(
        url: url, headers: headers, protocols: protocols)
      let shared = runtime.shared
      let opened = try await runtime.wsAwaitOpen(
        socketId: socketId, state: state, shared: shared)
      let inner = SocketInner(
        id: socketId,
        selectedProtocol: opened.protocolName,
        headers: opened.headers,
        state: state,
        shared: shared
      )
      return Socket(inner: inner)
    }
  }

  /// Starts building a WebSocket connection to `url` (`ws://` or `wss://`).
  public static func connect(_ url: String) -> Connect {
    Connect(url: url)
  }

  /// Opens a WebSocket connection directly with optional headers and subprotocols.
  public static func open(
    _ url: String,
    headers: [HTTP.Header] = [],
    protocols: [String] = []
  ) async throws -> Socket {
    var builder = Connect(url: url)
    builder.headers = headers
    builder.protocols = protocols
    return try await builder.open()
  }

  private let inner: SocketInner

  internal init(inner: SocketInner) {
    self.inner = inner
  }

  /// Negotiated subprotocol chosen by the server, or empty if none.
  public var `protocol`: String { inner.selectedProtocol }

  /// Negotiated subprotocol chosen by the server, or empty if none.
  public var selectedProtocol: String { inner.selectedProtocol }

  /// Handshake response headers reported by the host transport.
  public var headers: [HTTP.Header] { inner.headers }

  /// Case-insensitive lookup of the first handshake response header matching `name`.
  public func header(_ name: String) -> String? {
    inner.headers.first { asciiCaseInsensitiveEquals($0.name, name) }?.value
  }

  /// Splits this socket into independent send and receive halves for concurrent full-duplex use.
  public func split() -> (SocketSender, SocketReceiver) {
    (SocketSender(inner: inner), SocketReceiver(inner: inner))
  }

  public func sendText(_ text: String) async throws {
    try await sendInner(inner, kind: UInt8(EXACT_WS_TEXT), payload: Array(text.utf8))
  }

  public func sendBinary(_ bytes: [UInt8]) async throws {
    try await sendInner(inner, kind: UInt8(EXACT_WS_BINARY), payload: bytes)
  }

  public func send(_ message: Message) async throws {
    switch message {
    case .text(let text): try await sendText(text)
    case .binary(let bytes): try await sendBinary(bytes)
    case .ping(let bytes): try await ping(bytes)
    case .pong(let bytes): try await sendInner(inner, kind: UInt8(EXACT_WS_PONG), payload: bytes)
    }
  }

  public func ping(_ payload: [UInt8] = []) async throws {
    try await sendInner(inner, kind: UInt8(EXACT_WS_PING), payload: payload)
  }

  /// Waits until all queued outbound frames have been accepted by the transport.
  public func flush() async throws {
    try await flushInner(inner)
  }

  /// Receives the next message, returning `nil` once closed. Pulls messages on demand so a slow
  /// reader holds the sender back without unbounded buffering.
  public func recv() async throws -> Message? {
    try await recvInner(inner)
  }

  /// Returns close status details once the socket has closed.
  public var closeInfo: CloseInfo? {
    inner.state.closed
  }

  /// Flushes queued sends, sends an RFC 6455 close frame (`1000` or `3000...4999`), and awaits
  /// the closing handshake.
  public func close(code: UInt16 = 1000, reason: String = "") async throws -> CloseInfo {
    try await closeInner(inner, code: code, reason: reason)
  }

  public struct AsyncIterator: AsyncIteratorProtocol {
    private let inner: SocketInner
    internal init(inner: SocketInner) { self.inner = inner }
    public mutating func next() async throws -> Message? {
      try await recvInner(inner)
    }
  }

  public func makeAsyncIterator() -> AsyncIterator {
    AsyncIterator(inner: inner)
  }
}

/// Sending half returned by `Socket.split()`.
public final class SocketSender: @unchecked Sendable {
  private let inner: SocketInner

  internal init(inner: SocketInner) {
    self.inner = inner
  }

  public var `protocol`: String { inner.selectedProtocol }
  public var selectedProtocol: String { inner.selectedProtocol }

  public func sendText(_ text: String) async throws {
    try await sendInner(inner, kind: UInt8(EXACT_WS_TEXT), payload: Array(text.utf8))
  }

  public func sendBinary(_ bytes: [UInt8]) async throws {
    try await sendInner(inner, kind: UInt8(EXACT_WS_BINARY), payload: bytes)
  }

  public func send(_ message: Socket.Message) async throws {
    switch message {
    case .text(let text): try await sendText(text)
    case .binary(let bytes): try await sendBinary(bytes)
    case .ping(let bytes): try await ping(bytes)
    case .pong(let bytes): try await sendInner(inner, kind: UInt8(EXACT_WS_PONG), payload: bytes)
    }
  }

  public func ping(_ payload: [UInt8] = []) async throws {
    try await sendInner(inner, kind: UInt8(EXACT_WS_PING), payload: payload)
  }

  public func flush() async throws {
    try await flushInner(inner)
  }

  public func close(code: UInt16 = 1000, reason: String = "") async throws -> Socket.CloseInfo {
    try await closeInner(inner, code: code, reason: reason)
  }
}

/// Receiving half returned by `Socket.split()`.
public final class SocketReceiver: AsyncSequence, @unchecked Sendable {
  public typealias Element = Socket.Message

  private let inner: SocketInner

  internal init(inner: SocketInner) {
    self.inner = inner
  }

  public var `protocol`: String { inner.selectedProtocol }
  public var selectedProtocol: String { inner.selectedProtocol }

  public func recv() async throws -> Socket.Message? {
    try await recvInner(inner)
  }

  public var closeInfo: Socket.CloseInfo? {
    inner.state.closed
  }

  public struct AsyncIterator: AsyncIteratorProtocol {
    private let inner: SocketInner
    internal init(inner: SocketInner) { self.inner = inner }
    public mutating func next() async throws -> Socket.Message? {
      try await recvInner(inner)
    }
  }

  public func makeAsyncIterator() -> AsyncIterator {
    AsyncIterator(inner: inner)
  }
}

internal final class SocketInner: @unchecked Sendable {
  let id: UInt64
  let selectedProtocol: String
  let headers: [HTTP.Header]
  let state: WsSocketState
  private let shared: SharedState

  init(
    id: UInt64,
    selectedProtocol: String,
    headers: [HTTP.Header],
    state: WsSocketState,
    shared: SharedState
  ) {
    self.id = id
    self.selectedProtocol = selectedProtocol
    self.headers = headers
    self.state = state
    self.shared = shared
  }

  deinit {
    if !state.closeSent && state.closed == nil && state.failed == nil {
      shared.scheduleWsClose(id)
    }
  }
}

private func sendInner(_ inner: SocketInner, kind: UInt8, payload: [UInt8]) async throws {
  guard let runtime = currentRuntimeOnTurnThread() else {
    throw ExactError.code(
      "E_CONTEXT", "only the code of a source can do this, on the library's thread")
  }
  try await runtime.wsSend(socketId: inner.id, state: inner.state, kind: kind, payload: payload)
}

private func flushInner(_ inner: SocketInner) async throws {
  guard let runtime = currentRuntimeOnTurnThread() else {
    throw ExactError.code(
      "E_CONTEXT", "only the code of a source can do this, on the library's thread")
  }
  try await runtime.wsFlush(state: inner.state)
}

private func recvInner(_ inner: SocketInner) async throws -> Socket.Message? {
  guard let runtime = currentRuntimeOnTurnThread() else {
    throw ExactError.code(
      "E_CONTEXT", "only the code of a source can do this, on the library's thread")
  }
  return try await runtime.wsRecv(socketId: inner.id, state: inner.state)
}

private func closeInner(
  _ inner: SocketInner, code: UInt16, reason: String
) async throws -> Socket.CloseInfo {
  guard let runtime = currentRuntimeOnTurnThread() else {
    throw ExactError.code(
      "E_CONTEXT", "only the code of a source can do this, on the library's thread")
  }
  return try await runtime.wsClose(
    socketId: inner.id, state: inner.state, code: code, reason: reason)
}
