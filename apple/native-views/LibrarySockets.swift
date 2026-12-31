import Foundation

#if EXACT_BENCH_CA
  import Security
#endif

// Pooled URLSessionWebSocketTask client for compiled app code on Apple hosts (LLP 1279 step 5b).
//
// One LibrarySocketsPool belongs to each opened library and closes when the opening closes (P12).
// - Supports arbitrary numbers of simultaneous sockets (httpMaximumConnectionsPerHost = 1000).
// - Supports custom handshake headers, subprotocols, text & binary messages of any size, pings,
//   and RFC 6455 close codes and reasons.
// - Applies true receive backpressure: calls task.receive() only while credits > 0.

final class LibrarySocketsPool: NSObject, URLSessionWebSocketDelegate, @unchecked Sendable {
  typealias OnEvent =
    @convention(c) (
      UnsafeMutableRawPointer?, UInt64, UInt8, UInt64, UInt16,
      UnsafePointer<UInt8>?, Int, UnsafePointer<UInt8>?, Int
    ) -> Void
  typealias Release = @convention(c) (UnsafeMutableRawPointer?) -> Void

  private static let evOpened: UInt8 = 1
  private static let evMessage: UInt8 = 2
  private static let evSent: UInt8 = 3
  private static let evClosed: UInt8 = 4
  private static let evFailed: UInt8 = 5

  private static let wsText: UInt8 = 1
  private static let wsBinary: UInt8 = 2
  private static let wsPing: UInt8 = 3
  private static let wsPong: UInt8 = 4

  private final class Entry {
    let id: UInt64
    var task: URLSessionWebSocketTask?
    var opened = false
    var terminated = false
    var credits: UInt32 = 0
    var receiving = false

    init(id: UInt64) {
      self.id = id
    }
  }

  private let lock = NSLock()
  private let context: UnsafeMutableRawPointer?
  private let onEvent: OnEvent
  private let releaseContext: Release
  private var session: URLSession!
  private var byID: [UInt64: Entry] = [:]
  private var byTaskID: [Int: Entry] = [:]
  private var closed = false
  private var released = false

  init(
    context: UnsafeMutableRawPointer?,
    onEvent: @escaping OnEvent,
    release: @escaping Release
  ) {
    self.context = context
    self.onEvent = onEvent
    self.releaseContext = release
    super.init()
    let config = URLSessionConfiguration.ephemeral
    config.httpCookieStorage = nil
    config.urlCache = nil
    config.urlCredentialStorage = nil
    config.httpMaximumConnectionsPerHost = 1000
    config.timeoutIntervalForRequest = 7 * 86_400
    config.timeoutIntervalForResource = 7 * 86_400
    let dq = DispatchQueue(label: "exact.library.sockets", qos: .userInitiated)
    let q = OperationQueue()
    q.name = "exact.library.sockets"
    q.qualityOfService = .userInitiated
    q.maxConcurrentOperationCount = 1
    q.underlyingQueue = dq
    self.session = URLSession(configuration: config, delegate: self, delegateQueue: q)
  }

  func connect(id: UInt64, spec: UnsafeBufferPointer<UInt8>) {
    guard let parsed = decodeConnectSpec(spec), let url = URL(string: parsed.url) else {
      emitFailed(id: id, message: "malformed WebSocket connect spec")
      return
    }
    var req = URLRequest(url: url)
    req.cachePolicy = .reloadIgnoringLocalCacheData
    req.httpShouldHandleCookies = false
    for (k, v) in parsed.headers {
      req.addValue(v, forHTTPHeaderField: k)
    }
    if !parsed.protocols.isEmpty {
      req.setValue(
        parsed.protocols.joined(separator: ", "), forHTTPHeaderField: "Sec-WebSocket-Protocol")
    }

    lock.lock()
    if closed {
      lock.unlock()
      return
    }
    let session = self.session!
    let task = session.webSocketTask(with: req)
    task.maximumMessageSize = Int.max
    let entry = Entry(id: id)
    entry.task = task
    byID[id] = entry
    byTaskID[task.taskIdentifier] = entry
    lock.unlock()
    task.resume()
  }

  func send(id: UInt64, seq: UInt64, kind: UInt8, payload: UnsafeBufferPointer<UInt8>) {
    lock.lock()
    guard let entry = byID[id], !entry.terminated, !closed, let task = entry.task else {
      lock.unlock()
      emitSent(id: id, seq: seq, ok: false, reason: "WebSocket is closed")
      return
    }
    lock.unlock()

    let data =
      payload.count > 0 && payload.baseAddress != nil
      ? Data(bytes: payload.baseAddress!, count: payload.count)
      : Data()

    switch kind {
    case Self.wsText:
      let text = String(decoding: data, as: UTF8.self)
      task.send(.string(text)) { [weak self] err in
        guard let self else { return }
        if let err {
          self.emitSent(id: id, seq: seq, ok: false, reason: err.localizedDescription)
        } else {
          self.emitSent(id: id, seq: seq, ok: true, reason: "")
        }
      }
    case Self.wsBinary:
      task.send(.data(data)) { [weak self] err in
        guard let self else { return }
        if let err {
          self.emitSent(id: id, seq: seq, ok: false, reason: err.localizedDescription)
        } else {
          self.emitSent(id: id, seq: seq, ok: true, reason: "")
        }
      }
    case Self.wsPing:
      task.sendPing { [weak self] err in
        guard let self else { return }
        if let err {
          self.emitSent(id: id, seq: seq, ok: false, reason: err.localizedDescription)
        } else {
          self.emitSent(id: id, seq: seq, ok: true, reason: "")
        }
      }
    default:
      emitSent(id: id, seq: seq, ok: false, reason: "unsupported WebSocket send kind \(kind)")
    }
  }

  func read(id: UInt64, credits: UInt32) {
    guard credits > 0 else { return }
    var shouldPump: (Entry, URLSessionWebSocketTask)?
    lock.lock()
    if let entry = byID[id], !entry.terminated, !closed, let task = entry.task {
      entry.credits = entry.credits &+ credits
      if entry.opened && !entry.receiving && entry.credits > 0 {
        entry.receiving = true
        shouldPump = (entry, task)
      }
    }
    lock.unlock()
    if let (entry, task) = shouldPump {
      pumpReceive(entry: entry, task: task)
    }
  }

  private func pumpReceive(entry: Entry, task: URLSessionWebSocketTask) {
    task.receive { [weak self, weak entry] result in
      guard let self, let entry else { return }
      switch result {
      case .success(let message):
        let (kind, bytes): (UInt8, Data)
        switch message {
        case .string(let text):
          kind = Self.wsText
          bytes = Data(text.utf8)
        case .data(let data):
          kind = Self.wsBinary
          bytes = data
        @unknown default:
          kind = Self.wsBinary
          bytes = Data()
        }
        var nextTask: URLSessionWebSocketTask?
        var shouldDeliver = false
        self.lock.lock()
        if !entry.terminated && !self.closed {
          shouldDeliver = true
          if entry.credits > 0 {
            entry.credits -= 1
          }
          if entry.credits > 0, let t = entry.task {
            nextTask = t
          } else {
            entry.receiving = false
          }
        } else {
          entry.receiving = false
        }
        self.lock.unlock()
        if shouldDeliver {
          self.emitMessage(id: entry.id, kind: kind, data: bytes)
        }
        if let nextTask {
          self.pumpReceive(entry: entry, task: nextTask)
        }
      case .failure(let error):
        self.lock.lock()
        entry.receiving = false
        let shouldReport = !entry.terminated && !self.closed
        if shouldReport {
          entry.terminated = true
          self.byID.removeValue(forKey: entry.id)
          self.byTaskID.removeValue(forKey: task.taskIdentifier)
        }
        let code = task.closeCode
        let reasonData = task.closeReason
        let wasOpened = entry.opened
        self.lock.unlock()
        if shouldReport {
          if code != .invalid {
            let reason = reasonData.flatMap { String(data: $0, encoding: .utf8) } ?? ""
            self.emitClosed(
              id: entry.id, code: UInt16(clamping: code.rawValue), reason: reason, clean: true)
          } else if wasOpened {
            self.emitClosed(
              id: entry.id, code: 1006, reason: error.localizedDescription, clean: false)
          } else {
            self.emitFailed(id: entry.id, message: error.localizedDescription)
          }
        }
      }
    }
  }

  func closeSocket(id: UInt64, code: UInt16, reasonBuf: UnsafeBufferPointer<UInt8>) {
    let reason =
      reasonBuf.count > 0 && reasonBuf.baseAddress != nil
      ? String(decoding: reasonBuf, as: UTF8.self)
      : ""
    lock.lock()
    guard let entry = byID.removeValue(forKey: id), !entry.terminated else {
      lock.unlock()
      return
    }
    entry.terminated = true
    let task = entry.task
    if let tid = task?.taskIdentifier {
      byTaskID.removeValue(forKey: tid)
    }
    lock.unlock()

    let closeCode = URLSessionWebSocketTask.CloseCode(rawValue: Int(code)) ?? .normalClosure
    task?.cancel(with: closeCode, reason: Data(reason.utf8))
    emitClosed(id: id, code: code, reason: reason, clean: true)
  }

  func dropSocket(id: UInt64) {
    lock.lock()
    guard let entry = byID.removeValue(forKey: id) else {
      lock.unlock()
      return
    }
    entry.terminated = true
    let task = entry.task
    if let tid = task?.taskIdentifier {
      byTaskID.removeValue(forKey: tid)
    }
    lock.unlock()
    task?.cancel(with: .goingAway, reason: nil)
  }

  func closePool() {
    lock.lock()
    if closed {
      lock.unlock()
      return
    }
    closed = true
    let entries = Array(byID.values)
    byID.removeAll()
    byTaskID.removeAll()
    for entry in entries {
      entry.terminated = true
    }
    let session = self.session
    lock.unlock()
    session?.invalidateAndCancel()
  }

  // MARK: - URLSessionWebSocketDelegate

  #if EXACT_BENCH_CA
    func urlSession(
      _ session: URLSession, didReceive challenge: URLAuthenticationChallenge,
      completionHandler: @escaping (URLSession.AuthChallengeDisposition, URLCredential?) -> Void
    ) {
      if challenge.protectionSpace.authenticationMethod == NSURLAuthenticationMethodServerTrust,
        let trust = challenge.protectionSpace.serverTrust,
        let caPath = ProcessInfo.processInfo.environment["EXACT_BENCH_CA_DER"],
        let caData = try? Data(contentsOf: URL(fileURLWithPath: caPath)),
        let cert = SecCertificateCreateWithData(nil, caData as CFData)
      {
        SecTrustSetAnchorCertificates(trust, [cert] as CFArray)
        SecTrustSetAnchorCertificatesOnly(trust, true)
        if SecTrustEvaluateWithError(trust, nil) {
          completionHandler(.useCredential, URLCredential(trust: trust))
          return
        }
      }
      completionHandler(.performDefaultHandling, nil)
    }
  #endif

  func urlSession(
    _ session: URLSession, webSocketTask: URLSessionWebSocketTask,
    didOpenWithProtocol protocolName: String?
  ) {
    var shouldPump: Entry?
    lock.lock()
    guard let entry = byTaskID[webSocketTask.taskIdentifier], !entry.terminated, !closed else {
      lock.unlock()
      webSocketTask.cancel(with: .goingAway, reason: nil)
      return
    }
    entry.opened = true
    if entry.credits > 0 && !entry.receiving {
      entry.receiving = true
      shouldPump = entry
    }
    let id = entry.id
    lock.unlock()

    let fields = (webSocketTask.response as? HTTPURLResponse)?.allHeaderFields ?? [:]
    let proto = protocolName ?? ""
    let encodedHeaders = encodeWsHeaders(fields)
    let protoBytes = Array(proto.utf8)
    protoBytes.withUnsafeBufferPointer { pBuf in
      encodedHeaders.withUnsafeBufferPointer { hBuf in
        onEvent(
          context, id, Self.evOpened, 0, 0,
          pBuf.baseAddress, pBuf.count,
          hBuf.baseAddress, hBuf.count)
      }
    }
    if let entry = shouldPump {
      pumpReceive(entry: entry, task: webSocketTask)
    }
  }

  func urlSession(
    _ session: URLSession, webSocketTask: URLSessionWebSocketTask,
    didCloseWith closeCode: URLSessionWebSocketTask.CloseCode, reason: Data?
  ) {
    lock.lock()
    guard let entry = byTaskID.removeValue(forKey: webSocketTask.taskIdentifier),
      !entry.terminated, !closed
    else {
      lock.unlock()
      return
    }
    entry.terminated = true
    byID.removeValue(forKey: entry.id)
    lock.unlock()
    let reasonStr = reason.flatMap { String(data: $0, encoding: .utf8) } ?? ""
    emitClosed(
      id: entry.id, code: UInt16(clamping: closeCode.rawValue), reason: reasonStr, clean: true)
  }

  func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
    lock.lock()
    guard let entry = byTaskID.removeValue(forKey: task.taskIdentifier),
      !entry.terminated, !closed
    else {
      lock.unlock()
      return
    }
    entry.terminated = true
    byID.removeValue(forKey: entry.id)
    let wasOpened = entry.opened
    lock.unlock()
    if let error {
      if wasOpened {
        emitClosed(id: entry.id, code: 1006, reason: error.localizedDescription, clean: false)
      } else {
        emitFailed(id: entry.id, message: error.localizedDescription)
      }
    } else {
      emitClosed(id: entry.id, code: 1000, reason: "", clean: true)
    }
  }

  func urlSession(_ session: URLSession, didBecomeInvalidWithError error: Error?) {
    lock.lock()
    let shouldRelease = !released
    released = true
    self.session = nil
    lock.unlock()
    if shouldRelease {
      releaseContext(context)
    }
  }

  // MARK: - Event helpers

  private func emitMessage(id: UInt64, kind: UInt8, data: Data) {
    data.withUnsafeBytes { raw in
      onEvent(
        context, id, Self.evMessage, UInt64(kind), 0,
        raw.bindMemory(to: UInt8.self).baseAddress, raw.count, nil, 0)
    }
  }

  private func emitSent(id: UInt64, seq: UInt64, ok: Bool, reason: String) {
    let bytes = Array(reason.utf8)
    bytes.withUnsafeBufferPointer { buf in
      onEvent(context, id, Self.evSent, seq, ok ? 1 : 0, buf.baseAddress, buf.count, nil, 0)
    }
  }

  private func emitClosed(id: UInt64, code: UInt16, reason: String, clean: Bool) {
    let bytes = Array(reason.utf8)
    bytes.withUnsafeBufferPointer { buf in
      onEvent(
        context, id, Self.evClosed, clean ? 1 : 0, code, buf.baseAddress, buf.count, nil, 0)
    }
  }

  private func emitFailed(id: UInt64, message: String) {
    let bytes = Array(message.utf8)
    bytes.withUnsafeBufferPointer { buf in
      onEvent(context, id, Self.evFailed, 0, 0, buf.baseAddress, buf.count, nil, 0)
    }
  }
}

private func readWsU32(_ buf: UnsafeBufferPointer<UInt8>, _ at: inout Int) -> Int? {
  guard at + 4 <= buf.count else { return nil }
  let v =
    UInt32(buf[at])
    | (UInt32(buf[at + 1]) << 8)
    | (UInt32(buf[at + 2]) << 16)
    | (UInt32(buf[at + 3]) << 24)
  at += 4
  return Int(v)
}

private func readWsString(_ buf: UnsafeBufferPointer<UInt8>, _ at: inout Int) -> String? {
  guard let len = readWsU32(buf, &at), at + len <= buf.count else { return nil }
  let slice = UnsafeBufferPointer(start: buf.baseAddress?.advanced(by: at), count: len)
  at += len
  return String(decoding: slice, as: UTF8.self)
}

private func decodeConnectSpec(
  _ buf: UnsafeBufferPointer<UInt8>
) -> (url: String, headers: [(String, String)], protocols: [String])? {
  var at = 0
  guard let url = readWsString(buf, &at),
    let hCount = readWsU32(buf, &at)
  else { return nil }
  var headers: [(String, String)] = []
  headers.reserveCapacity(hCount)
  for _ in 0..<hCount {
    guard let k = readWsString(buf, &at), let v = readWsString(buf, &at) else { return nil }
    headers.append((k, v))
  }
  guard let pCount = readWsU32(buf, &at) else { return nil }
  var protocols: [String] = []
  protocols.reserveCapacity(pCount)
  for _ in 0..<pCount {
    guard let p = readWsString(buf, &at) else { return nil }
    protocols.append(p)
  }
  return at == buf.count ? (url, headers, protocols) : nil
}

private func appendWsU32(_ value: UInt32, to out: inout [UInt8]) {
  out.append(UInt8(truncatingIfNeeded: value))
  out.append(UInt8(truncatingIfNeeded: value >> 8))
  out.append(UInt8(truncatingIfNeeded: value >> 16))
  out.append(UInt8(truncatingIfNeeded: value >> 24))
}

private func encodeWsHeaders(_ fields: [AnyHashable: Any]) -> [UInt8] {
  var out: [UInt8] = [0, 0, 0, 0]
  var count: UInt32 = 0
  for (k, v) in fields {
    guard let name = k as? String, let value = v as? String else { continue }
    let nu = name.utf8
    let vu = value.utf8
    appendWsU32(UInt32(nu.count), to: &out)
    out.append(contentsOf: nu)
    appendWsU32(UInt32(vu.count), to: &out)
    out.append(contentsOf: vu)
    count += 1
  }
  out[0] = UInt8(truncatingIfNeeded: count)
  out[1] = UInt8(truncatingIfNeeded: count >> 8)
  out[2] = UInt8(truncatingIfNeeded: count >> 16)
  out[3] = UInt8(truncatingIfNeeded: count >> 24)
  return out
}

// MARK: - C FFI entry points

func openLibrarySockets(
  _ context: UnsafeMutableRawPointer?,
  _ onEvent: LibrarySocketsPool.OnEvent?,
  _ release: LibrarySocketsPool.Release?
) -> UnsafeMutableRawPointer? {
  guard let onEvent, let release else { return nil }
  let pool = LibrarySocketsPool(context: context, onEvent: onEvent, release: release)
  return Unmanaged.passRetained(pool).toOpaque()
}

func connectLibrarySocket(
  _ poolPtr: UnsafeMutableRawPointer?,
  _ id: UInt64,
  _ spec: UnsafePointer<UInt8>?,
  _ specLen: Int
) {
  guard let poolPtr else { return }
  Unmanaged<LibrarySocketsPool>.fromOpaque(poolPtr).takeUnretainedValue().connect(
    id: id, spec: UnsafeBufferPointer(start: spec, count: specLen))
}

func sendLibrarySocket(
  _ poolPtr: UnsafeMutableRawPointer?,
  _ id: UInt64,
  _ seq: UInt64,
  _ kind: UInt8,
  _ payload: UnsafePointer<UInt8>?,
  _ payloadLen: Int
) {
  guard let poolPtr else { return }
  Unmanaged<LibrarySocketsPool>.fromOpaque(poolPtr).takeUnretainedValue().send(
    id: id, seq: seq, kind: kind, payload: UnsafeBufferPointer(start: payload, count: payloadLen))
}

func readLibrarySocket(_ poolPtr: UnsafeMutableRawPointer?, _ id: UInt64, _ credits: UInt32) {
  guard let poolPtr else { return }
  Unmanaged<LibrarySocketsPool>.fromOpaque(poolPtr).takeUnretainedValue().read(
    id: id, credits: credits)
}

func closeLibrarySocket(
  _ poolPtr: UnsafeMutableRawPointer?,
  _ id: UInt64,
  _ code: UInt16,
  _ reason: UnsafePointer<UInt8>?,
  _ reasonLen: Int
) {
  guard let poolPtr else { return }
  Unmanaged<LibrarySocketsPool>.fromOpaque(poolPtr).takeUnretainedValue().closeSocket(
    id: id, code: code, reasonBuf: UnsafeBufferPointer(start: reason, count: reasonLen))
}

func dropLibrarySocket(_ poolPtr: UnsafeMutableRawPointer?, _ id: UInt64) {
  guard let poolPtr else { return }
  Unmanaged<LibrarySocketsPool>.fromOpaque(poolPtr).takeUnretainedValue().dropSocket(id: id)
}

func closeLibrarySockets(_ poolPtr: UnsafeMutableRawPointer?) {
  guard let poolPtr else { return }
  Unmanaged<LibrarySocketsPool>.fromOpaque(poolPtr).takeRetainedValue().closePool()
}

func installLibrarySockets(_ worker: UnsafeMutableRawPointer) -> Bool {
  var hooks = ExactLibrarySocketsHooks(
    open: openLibrarySockets,
    connect: connectLibrarySocket,
    send: sendLibrarySocket,
    read: readLibrarySocket,
    close_socket: closeLibrarySocket,
    drop_socket: dropLibrarySocket,
    close_pool: closeLibrarySockets
  )
  return withUnsafePointer(to: &hooks) { ptr in
    exact_library_sockets_install(worker, ptr)
  }
}
