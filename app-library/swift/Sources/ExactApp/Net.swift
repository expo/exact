// Streaming HTTP replies, streaming/file upload bodies, progress callbacks, and background
// transfers for `app.swift` (LLP 1279 step 5b).

import CExactLibrary

/// Internal marker for errors that fail only the active source call (`EXACT_FAIL`) instead of
/// ending the library turn.
internal protocol ExactFailError: Error {
  var exactCode: String { get }
  var exactMessage: String { get }
}

extension ExactError: ExactFailError {
  internal var exactCode: String { code }
  internal var exactMessage: String { message }
}

extension HTTP {
  /// Classification of a network, HTTP, transfer, or WebSocket failure shared across all hosts.
  public enum ErrorKind: Equatable, Sendable {
    case timeout
    case noConnection
    case nameNotFound
    case tls
    case refusedByGrant
    case cancelled
    case httpStatus
    case invalidInput
    case `protocol`
    /// No server has the request, or the only one that had it refused it with 401. Sending it
    /// again cannot do its work twice.
    case unsent
    case other

    internal init(wire code: UInt8) {
      switch Int32(code) {
      case Int32(EXACT_NET_ERR_TIMEOUT): self = .timeout
      case Int32(EXACT_NET_ERR_NO_CONNECTION): self = .noConnection
      case Int32(EXACT_NET_ERR_NAME_NOT_FOUND): self = .nameNotFound
      case Int32(EXACT_NET_ERR_TLS): self = .tls
      case Int32(EXACT_NET_ERR_REFUSED_BY_GRANT): self = .refusedByGrant
      case Int32(EXACT_NET_ERR_CANCELLED): self = .cancelled
      case Int32(EXACT_NET_ERR_HTTP_STATUS): self = .httpStatus
      case Int32(EXACT_NET_ERR_INVALID_INPUT): self = .invalidInput
      case Int32(EXACT_NET_ERR_PROTOCOL): self = .protocol
      case Int32(EXACT_NET_ERR_UNSENT): self = .unsent
      default: self = .other
      }
    }
  }

  /// Foreground HTTP upload or download progress sample.
  public struct Progress: Equatable, Sendable {
    /// True for request body upload progress, false for response download progress.
    public let upload: Bool
    public let bytesDone: UInt64
    public let bytesTotal: UInt64?

    public init(upload: Bool, bytesDone: UInt64, bytesTotal: UInt64?) {
      self.upload = upload
      self.bytesDone = bytesDone
      self.bytesTotal = bytesTotal
    }
  }

  /// Why an HTTP request or background transfer failed.
  public struct Error: Swift.Error, ExactFailError, Equatable, Sendable, CustomStringConvertible {
    public let kind: ErrorKind
    public let code: String
    public let status: UInt16?
    public let headers: [Header]
    public let message: String

    internal var exactCode: String { code }
    internal var exactMessage: String { message }

    public var description: String { message }

    public init(
      kind: ErrorKind,
      code: String = "E_NETWORK",
      status: UInt16? = nil,
      headers: [Header] = [],
      message: String
    ) {
      self.kind = kind
      self.code = code
      self.status = status
      self.headers = headers
      self.message = message
    }

    internal static func fromWire(kindCode: UInt8, message: String) -> Error {
      Error(kind: ErrorKind(wire: kindCode), code: "E_NETWORK", message: message)
    }

    /// Finds the first error header whose name matches without regard to ASCII case.
    public func header(_ name: String) -> String? {
      headers.first { asciiCaseInsensitiveEquals($0.name, name) }?.value
    }
  }

  /// Streaming HTTP reply returned by `Request.open()` as soon as status and headers arrive.
  ///
  /// Dropping `StreamReply` before EOF cancels the underlying host request cleanly.
  public final class StreamReply: AsyncSequence, @unchecked Sendable {
    public typealias Element = [UInt8]

    public let status: UInt16
    public let headers: [Header]
    internal let requestId: UInt64
    internal let state: HttpStreamState
    private let shared: SharedState
    private var finished = false

    internal init(
      status: UInt16,
      headers: [Header],
      requestId: UInt64,
      state: HttpStreamState,
      shared: SharedState
    ) {
      self.status = status
      self.headers = headers
      self.requestId = requestId
      self.state = state
      self.shared = shared
    }

    deinit {
      if !finished && !state.done {
        shared.scheduleHttpCancel(requestId)
      }
    }

    /// Finds the first header whose name matches without regard to ASCII case.
    public func header(_ name: String) -> String? {
      headers.first { asciiCaseInsensitiveEquals($0.name, name) }?.value
    }

    /// Reads the next chunk of the response body, returning `nil` at EOF.
    ///
    /// A slow reader holds the host transport back without filling memory. A cancelled read
    /// leaves the reply open.
    public func chunk() async throws -> [UInt8]? {
      if finished { return nil }
      guard let runtime = currentRuntimeOnTurnThread() else {
        throw ExactError.code(
          "E_CONTEXT", "only the code of a source can do this, on the library's thread")
      }
      let next = try await runtime.nextHttpChunk(requestId: requestId, state: state)
      if next == nil { finished = true }
      return next
    }

    /// Collects all remaining body chunks into a single byte array.
    public func bytes() async throws -> [UInt8] {
      guard let first = try await chunk() else { return [] }
      if state.done && state.chunks.isEmpty && state.error == nil {
        finished = true
        return first
      }
      var out = first
      while let part = try await chunk() {
        out.append(contentsOf: part)
      }
      return out
    }

    /// Collects all remaining body chunks as strict UTF-8 text.
    public func text() async throws -> String {
      let data = try await bytes()
      guard let decoded = decodeValidUTF8(data) else {
        throw Error(kind: .protocol, code: "E_UTF8", message: "reply body is not valid UTF-8")
      }
      return decoded
    }

    public struct AsyncIterator: AsyncIteratorProtocol {
      private let reply: StreamReply
      internal init(reply: StreamReply) { self.reply = reply }
      public mutating func next() async throws -> [UInt8]? {
        try await reply.chunk()
      }
    }

    public func makeAsyncIterator() -> AsyncIterator {
      AsyncIterator(reply: self)
    }
  }

  /// Reply returned by `Request.saveToFile(_:)` once the host publishes the staged file.
  public struct FileReply: Equatable, Sendable {
    public let status: UInt16
    public let headers: [Header]
    public let bytesWritten: UInt64

    public init(status: UInt16, headers: [Header] = [], bytesWritten: UInt64) {
      self.status = status
      self.headers = headers
      self.bytesWritten = bytesWritten
    }

    public func header(_ name: String) -> String? {
      headers.first { asciiCaseInsensitiveEquals($0.name, name) }?.value
    }
  }

  /// Push handle for an incremental streaming HTTP request body.
  public final class BodySender: @unchecked Sendable {
    internal let state: UploadChannelState

    internal init(state: UploadChannelState) {
      self.state = state
    }

    /// Sends the next chunk of the request body, waiting for transport demand when needed.
    public func send(_ chunk: [UInt8]) async throws {
      guard let runtime = currentRuntimeOnTurnThread() else {
        throw ExactError.code(
          "E_CONTEXT", "only the code of a source can do this, on the library's thread")
      }
      try await runtime.uploadSend(state: state, bytes: chunk)
    }

    /// Sends UTF-8 text as the next chunk of the request body.
    public func send(_ text: String) async throws {
      try await send(Array(text.utf8))
    }

    /// Finishes the request body stream cleanly (EOF).
    public func close() {
      if let runtime = currentRuntimeOnTurnThread() {
        runtime.uploadClose(state: state)
      } else {
        state.closeOffThread()
      }
    }

    deinit {
      close()
    }
  }

  /// Stream handle passed to `HTTP.Request.bodyStream(_:)`.
  public struct BodyStream: @unchecked Sendable {
    internal let length: UInt64?
    internal let state: UploadChannelState
  }

  /// Creates a streaming request body of unknown length.
  public static func bodyChannel() -> (BodySender, BodyStream) {
    let state = UploadChannelState(shared: currentRuntimeOnTurnThread()?.shared)
    return (BodySender(state: state), BodyStream(length: nil, state: state))
  }

  /// Creates a streaming request body with a known `Content-Length` of `length` bytes.
  public static func bodyChannel(length: UInt64) -> (BodySender, BodyStream) {
    let state = UploadChannelState(shared: currentRuntimeOnTurnThread()?.shared)
    return (BodySender(state: state), BodyStream(length: length, state: state))
  }

  // MARK: - Background Transfers

  /// Direction of a background HTTP transfer.
  public enum TransferDirection: String, Equatable, Sendable {
    case download
    case upload
  }

  /// Current state of a persisted background HTTP transfer.
  public enum TransferState: String, Equatable, Sendable {
    case queued
    case running
    case completed
    case failed
    case cancelled
  }

  /// Snapshot of one background HTTP transfer surviving suspension and relaunch.
  public struct TransferInfo: Equatable, Sendable {
    public let id: String
    public let direction: TransferDirection
    public let url: String
    public let filePath: String
    public let state: TransferState
    public let bytesDone: UInt64
    public let bytesTotal: UInt64?
    public let status: UInt16?
    public let error: String?
    public let responseHeaders: [Header]
    public let responseBody: [UInt8]?

    public func responseHeader(_ name: String) -> String? {
      responseHeaders.first { asciiCaseInsensitiveEquals($0.name, name) }?.value
    }
  }

  /// Live progress or completion event delivered for a background HTTP transfer.
  public enum TransferEvent: Equatable, Sendable {
    case progress(id: String, bytesDone: UInt64, bytesTotal: UInt64?)
    case completed(
      id: String,
      status: UInt16,
      bytesDone: UInt64,
      responseHeaders: [Header],
      responseBody: [UInt8]?
    )
    case failed(id: String, error: String)
    case cancelled(id: String)

    internal static func fromWire(
      id: String,
      kind: UInt8,
      bytesDone: UInt64,
      bytesTotal: UInt64?,
      status: UInt16?,
      error: String?,
      responseHeaders: [Header],
      responseBody: [UInt8]?
    ) -> TransferEvent? {
      switch Int32(kind) {
      case Int32(EXACT_TRANSFER_EVENT_PROGRESS):
        return .progress(id: id, bytesDone: bytesDone, bytesTotal: bytesTotal)
      case Int32(EXACT_TRANSFER_EVENT_COMPLETED):
        return .completed(
          id: id,
          status: status ?? 200,
          bytesDone: bytesDone,
          responseHeaders: responseHeaders,
          responseBody: responseBody
        )
      case Int32(EXACT_TRANSFER_EVENT_FAILED):
        return .failed(id: id, error: error ?? "")
      case Int32(EXACT_TRANSFER_EVENT_CANCELLED):
        return .cancelled(id: id)
      default:
        return nil
      }
    }
  }

  /// Builder for starting a background HTTP download or upload that survives suspension.
  public struct TransferBuilder: Sendable {
    internal let action: UInt8
    internal var transferId: String
    internal var methodName: String
    internal let url: String
    internal var headers: [Header]
    internal let filePath: String
    internal var userInitiatedTitle: String?
    internal var userInitiatedBody: String?

    /// Sets a stable caller-chosen transfer identifier to find it again on a later launch.
    public func id(_ id: String) -> TransferBuilder {
      var copy = self
      copy.transferId = id
      return copy
    }

    public func method(_ method: String) -> TransferBuilder {
      var copy = self
      copy.methodName = method
      return copy
    }

    public func header(_ name: String, _ value: String) -> TransferBuilder {
      var copy = self
      copy.headers.append(Header(name: name, value: value))
      return copy
    }

    public func bearer(_ token: String) -> TransferBuilder {
      header("Authorization", "Bearer \(token)")
    }

    /// Requests a user-initiated data transfer with a progress notification where supported.
    public func userInitiated(_ title: String, body: String? = nil) -> TransferBuilder {
      var copy = self
      copy.userInitiatedTitle = title
      copy.userInitiatedBody = body
      return copy
    }

    /// Starts and persists the background transfer with the host daemon.
    public func start() async throws -> TransferInfo {
      guard let runtime = currentRuntimeOnTurnThread() else {
        throw ExactError.code(
          "E_CONTEXT", "only the code of a source can do this, on the library's thread")
      }
      let hdrs = Value.list(headers.map { .list([.text($0.name), .text($0.value)]) })
      let notif: Value
      if let title = userInitiatedTitle {
        notif = .option(
          .list([
            .text(title),
            .option(userInitiatedBody.map { .text($0) }),
          ]))
      } else {
        notif = .option(nil)
      }
      let extra = Value.list([
        .text(methodName),
        .text(url),
        hdrs,
        .text(filePath),
        notif,
      ])
      do {
        let val = try await runtime.transferOp(action: action, transferId: transferId, extra: extra)
        return try decodeTransferInfo(val)
      } catch let err as ExactError {
        throw mapTransferError(err)
      }
    }
  }

  /// Starts building a background file download (`GET` by default) to `filePath`.
  public static func backgroundDownload(_ url: String, to filePath: String) -> TransferBuilder {
    TransferBuilder(
      action: UInt8(EXACT_TRANSFER_START_DOWNLOAD),
      transferId: "",
      methodName: "GET",
      url: url,
      headers: [],
      filePath: filePath
    )
  }

  /// Starts building a background file upload (`PUT` by default) from `filePath`.
  public static func backgroundUpload(_ url: String, from filePath: String) -> TransferBuilder {
    TransferBuilder(
      action: UInt8(EXACT_TRANSFER_START_UPLOAD),
      transferId: "",
      methodName: "PUT",
      url: url,
      headers: [],
      filePath: filePath
    )
  }

  /// Lists active and recently finished background transfers persisted by this app across launches.
  public static func backgroundTransfers() async throws -> [TransferInfo] {
    guard let runtime = currentRuntimeOnTurnThread() else {
      throw ExactError.code(
        "E_CONTEXT", "only the code of a source can do this, on the library's thread")
    }
    do {
      let val = try await runtime.transferOp(
        action: UInt8(EXACT_TRANSFER_LIST), transferId: "", extra: .unit)
      guard case .list(let rows) = val else {
        throw Error(
          kind: .protocol, code: "E_PROTOCOL", message: "invalid background transfer list reply")
      }
      return try rows.map(decodeTransferInfo)
    } catch let err as ExactError {
      throw mapTransferError(err)
    }
  }

  /// Queries the current status of one background transfer by `id`.
  public static func backgroundTransfer(_ id: String) async throws -> TransferInfo? {
    guard let runtime = currentRuntimeOnTurnThread() else {
      throw ExactError.code(
        "E_CONTEXT", "only the code of a source can do this, on the library's thread")
    }
    do {
      let val = try await runtime.transferOp(
        action: UInt8(EXACT_TRANSFER_STATUS), transferId: id, extra: .unit)
      guard case .option(let inner) = val else {
        throw Error(
          kind: .protocol, code: "E_PROTOCOL", message: "invalid background transfer status reply")
      }
      guard let inner else { return nil }
      return try decodeTransferInfo(inner)
    } catch let err as ExactError {
      throw mapTransferError(err)
    }
  }

  /// Cancels an active background transfer by `id`.
  public static func cancelBackgroundTransfer(_ id: String) async throws -> Bool {
    guard let runtime = currentRuntimeOnTurnThread() else {
      throw ExactError.code(
        "E_CONTEXT", "only the code of a source can do this, on the library's thread")
    }
    do {
      let val = try await runtime.transferOp(
        action: UInt8(EXACT_TRANSFER_CANCEL), transferId: id, extra: .unit)
      guard let ok = val.bool else {
        throw Error(
          kind: .protocol, code: "E_PROTOCOL", message: "invalid background transfer cancel reply")
      }
      return ok
    } catch let err as ExactError {
      throw mapTransferError(err)
    }
  }

  /// Removes a finished background transfer record and its persisted upload reply by `id`.
  public static func forgetBackgroundTransfer(_ id: String) async throws -> Bool {
    guard let runtime = currentRuntimeOnTurnThread() else {
      throw ExactError.code(
        "E_CONTEXT", "only the code of a source can do this, on the library's thread")
    }
    do {
      let val = try await runtime.transferOp(
        action: UInt8(EXACT_TRANSFER_FORGET), transferId: id, extra: .unit)
      guard let ok = val.bool else {
        throw Error(
          kind: .protocol, code: "E_PROTOCOL", message: "invalid background transfer forget reply")
      }
      return ok
    } catch let err as ExactError {
      throw mapTransferError(err)
    }
  }

  /// Stream of live background transfer progress and completion events.
  public final class TransferEvents: AsyncSequence, @unchecked Sendable {
    public typealias Element = TransferEvent

    private let subId: UInt64
    private let shared: SharedState
    private var closed = false

    internal init(subId: UInt64, shared: SharedState) {
      self.subId = subId
      self.shared = shared
    }

    public func next() async -> TransferEvent? {
      if closed { return nil }
      guard let runtime = currentRuntimeOnTurnThread() else { return nil }
      return await runtime.nextTransferEvent(subId: subId)
    }

    public func cancel() {
      guard !closed else { return }
      closed = true
      if let runtime = currentRuntimeOnTurnThread() {
        runtime.unsubscribeTransferOnTurnThread(subId)
      } else {
        shared.scheduleUnsubscribeTransfer(subId)
      }
    }

    deinit {
      if !closed {
        closed = true
        shared.scheduleUnsubscribeTransfer(subId)
      }
    }

    public struct AsyncIterator: AsyncIteratorProtocol {
      private let events: TransferEvents
      internal init(events: TransferEvents) { self.events = events }
      public mutating func next() async -> TransferEvent? {
        await events.next()
      }
    }

    public func makeAsyncIterator() -> AsyncIterator {
      AsyncIterator(events: self)
    }
  }

  /// Subscribes to progress and completion events for background HTTP transfers.
  public static func transferEvents() throws -> TransferEvents {
    guard let runtime = currentRuntimeOnTurnThread() else {
      throw ExactError.code(
        "E_CONTEXT", "only the code of a source can do this, on the library's thread")
    }
    let subId = runtime.subscribeTransfer()
    return TransferEvents(subId: subId, shared: runtime.shared)
  }
}

internal func mapTransferError(_ err: ExactError) -> HTTP.Error {
  let kind: HTTP.ErrorKind
  let code: String
  switch err.code {
  case "E_ALREADY_RUNNING": (kind, code) = (.invalidInput, "E_ALREADY_RUNNING")
  case "E_UNSUPPORTED": (kind, code) = (.other, "E_UNSUPPORTED")
  case "E_NETWORK": (kind, code) = (.noConnection, "E_NETWORK")
  case "E_DENIED": (kind, code) = (.refusedByGrant, "E_DENIED")
  case "E_INVALID": (kind, code) = (.invalidInput, "E_INVALID")
  case "E_CANCELLED": (kind, code) = (.cancelled, "E_CANCELLED")
  case "E_TIMEOUT": (kind, code) = (.timeout, "E_TIMEOUT")
  default: (kind, code) = (.other, "E_TRANSFER")
  }
  return HTTP.Error(kind: kind, code: code, message: err.message)
}

internal func decodeExactHeaders(_ value: Value) -> [HTTP.Header]? {
  guard case .list(let raw) = value else { return nil }
  var out: [HTTP.Header] = []
  out.reserveCapacity(raw.count)
  for pair in raw {
    guard case .list(let items) = pair,
      items.count == 2,
      let name = items[0].text,
      let val = items[1].text
    else { return nil }
    out.append(HTTP.Header(name: name, value: val))
  }
  return out
}

internal func decodeExactBase64(_ input: String) -> [UInt8]? {
  var out: [UInt8] = []
  out.reserveCapacity(input.utf8.count * 3 / 4)
  var buf: UInt32 = 0
  var bits: UInt32 = 0
  for b in input.utf8 {
    let v: UInt8
    switch b {
    case 65...90: v = b - 65
    case 97...122: v = b - 97 + 26
    case 48...57: v = b - 48 + 52
    case 43, 45: v = 62  // '+' or '-'
    case 47, 95: v = 63  // '/' or '_'
    case 61, 10, 13, 32, 9: continue
    default: return nil
    }
    buf = (buf << 6) | UInt32(v)
    bits += 6
    if bits >= 8 {
      bits -= 8
      out.append(UInt8(truncatingIfNeeded: buf >> bits))
      buf &= (UInt32(1) << bits) - 1
    }
  }
  return out
}

private func decodeTransferInfo(_ val: Value) throws -> HTTP.TransferInfo {
  let bad = HTTP.Error(
    kind: .protocol, code: "E_PROTOCOL", message: "invalid background transfer info")
  guard case .list(let items) = val, items.count == 11 else { throw bad }
  guard let id = items[0].text,
    let dirStr = items[1].text,
    let direction = HTTP.TransferDirection(rawValue: dirStr),
    let url = items[2].text,
    let filePath = items[3].text,
    let stateStr = items[4].text,
    let state = HTTP.TransferState(rawValue: stateStr),
    let bytesDone = items[5].whole
  else { throw bad }

  let bytesTotal: UInt64?
  switch items[6] {
  case .option(nil): bytesTotal = nil
  case .option(let inner?):
    guard let n = inner.whole else { throw bad }
    bytesTotal = n
  default: throw bad
  }

  let status: UInt16?
  switch items[7] {
  case .option(nil): status = nil
  case .option(let inner?):
    guard let n = inner.whole, let u = UInt16(exactly: n) else { throw bad }
    status = u
  default: throw bad
  }

  let error: String?
  switch items[8] {
  case .option(nil): error = nil
  case .option(let inner?):
    guard let s = inner.text else { throw bad }
    error = s
  default: throw bad
  }

  guard let responseHeaders = decodeExactHeaders(items[9]) else { throw bad }

  let responseBody: [UInt8]?
  switch items[10] {
  case .option(nil): responseBody = nil
  case .option(let inner?):
    guard let b64 = inner.text, let decoded = decodeExactBase64(b64) else { throw bad }
    responseBody = decoded
  default: throw bad
  }

  return HTTP.TransferInfo(
    id: id,
    direction: direction,
    url: url,
    filePath: filePath,
    state: state,
    bytesDone: bytesDone,
    bytesTotal: bytesTotal,
    status: status,
    error: error,
    responseHeaders: responseHeaders,
    responseBody: responseBody
  )
}
