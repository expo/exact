import Foundation

// Pooled URLSession client for compiled app code (LLP 1279, step 2).
// One URLSession belongs to each opened library and closes when the opening closes (P12).
// Redirects are never followed by URLSession; Exact's carrier enforces grants, credentials, and
// literal private-IP rules on every hop. Writes are sent at most once (URLSession never retries
// non-GET/HEAD methods when a reused connection closes).
class LibraryHttpPool: NSObject, URLSessionDataDelegate, @unchecked Sendable {
  typealias Complete =
    @convention(c) (
      UnsafeMutableRawPointer?, UInt64, Bool, UInt16,
      UnsafePointer<UInt8>?, Int, UnsafePointer<UInt8>?, Int
    ) -> Void
  typealias Release = @convention(c) (UnsafeMutableRawPointer?) -> Void

  private final class ActiveTask {
    let id: UInt64
    var task: URLSessionDataTask?
    var redirectResponse: HTTPURLResponse?
    var body: Data?
    var timer: DispatchWorkItem?
    var cancelled = false
    var timedOut = false

    init(id: UInt64) {
      self.id = id
    }
  }

  // Seven days: leaves per-request timeoutInterval in control of silence without capping long
  // transfers (URLSession takes the shorter of configuration and request timeouts).
  private static let unlimitedSeconds: TimeInterval = 7 * 86_400
  private static let defaultIdleSeconds: TimeInterval = 60

  private let lock = NSLock()
  private let context: UnsafeMutableRawPointer?
  private let complete: Complete
  private let releaseContext: Release
  private let idleTimeout: TimeInterval
  private let queue: OperationQueue
  private var session: URLSession!
  private var byID: [UInt64: ActiveTask] = [:]
  private var byTaskID: [Int: ActiveTask] = [:]
  private var closed = false
  private var released = false

  init(
    context: UnsafeMutableRawPointer?, complete: @escaping Complete, release: @escaping Release,
    idleTimeout: TimeInterval = LibraryHttpPool.defaultIdleSeconds
  ) {
    self.context = context
    self.complete = complete
    self.releaseContext = release
    self.idleTimeout = idleTimeout
    let queue = OperationQueue()
    queue.name = "exact.library.http"
    queue.maxConcurrentOperationCount = 1
    self.queue = queue
    super.init()
    let config = URLSessionConfiguration.ephemeral
    config.httpCookieStorage = nil
    config.urlCache = nil
    config.urlCredentialStorage = nil
    // HTTP/1.1 has one request on a connection at a time. The system's 6 would let a few slow
    // replies hold up all others, and opening more than about 100 at once slows a first burst.
    config.httpMaximumConnectionsPerHost = 100
    config.timeoutIntervalForRequest = Self.unlimitedSeconds
    config.timeoutIntervalForResource = Self.unlimitedSeconds
    self.session = URLSession(configuration: config, delegate: self, delegateQueue: queue)
  }

  func start(
    id: UInt64,
    head: UnsafeBufferPointer<UInt8>,
    body: UnsafeBufferPointer<UInt8>,
    timeoutKind: UInt8,
    timeoutMs: UInt64
  ) {
    guard let parsed = decodeHead(head), let url = URL(string: parsed.url) else {
      deliverFailure(id: id, message: "malformed HTTP request")
      return
    }
    var request = URLRequest(url: url)
    request.httpMethod = parsed.method
    request.cachePolicy = .reloadIgnoringLocalCacheData
    request.httpShouldHandleCookies = false
    switch timeoutKind {
    case 1:
      request.timeoutInterval = Self.unlimitedSeconds
    case 2:
      request.timeoutInterval = max(0.001, Double(timeoutMs) / 1000.0)
    default:
      request.timeoutInterval = idleTimeout
    }
    for (name, value) in parsed.headers {
      request.addValue(value, forHTTPHeaderField: name)
    }
    if body.count > 0, let base = body.baseAddress {
      request.httpBody = Data(bytes: base, count: body.count)
    }

    lock.lock()
    if closed {
      lock.unlock()
      return
    }
    let session = self.session!
    let entry = ActiveTask(id: id)
    let task = session.dataTask(with: request)
    entry.task = task
    byID[id] = entry
    byTaskID[task.taskIdentifier] = entry
    if timeoutKind == 2 {
      let item = DispatchWorkItem { [weak self, weak entry] in
        guard let self, let entry else { return }
        self.expire(entry: entry)
      }
      entry.timer = item
      let delayMs = Int(min(timeoutMs, UInt64(Int.max / 2)))
      DispatchQueue.global(qos: .userInitiated).asyncAfter(
        deadline: .now() + .milliseconds(delayMs), execute: item)
    }
    lock.unlock()
    task.resume()
  }

  private func expire(entry: ActiveTask) {
    lock.lock()
    if entry.cancelled || byID[entry.id] !== entry {
      lock.unlock()
      return
    }
    entry.timedOut = true
    let task = entry.task
    lock.unlock()
    task?.cancel()
  }

  func cancel(id: UInt64) {
    lock.lock()
    guard let entry = byID.removeValue(forKey: id) else {
      lock.unlock()
      return
    }
    entry.cancelled = true
    entry.timer?.cancel()
    entry.timer = nil
    let task = entry.task
    if let tid = task?.taskIdentifier {
      byTaskID.removeValue(forKey: tid)
    }
    lock.unlock()
    task?.cancel()
  }

  func close() {
    lock.lock()
    if closed {
      lock.unlock()
      return
    }
    closed = true
    let active = Array(byID.values)
    byID.removeAll()
    byTaskID.removeAll()
    for entry in active {
      entry.cancelled = true
      entry.timer?.cancel()
      entry.timer = nil
    }
    let session = self.session
    lock.unlock()
    session?.invalidateAndCancel()
  }

  private func deliverFailure(id: UInt64, message: String) {
    let bytes = Array(message.utf8)
    bytes.withUnsafeBufferPointer { buf in
      complete(context, id, false, 0, nil, 0, buf.baseAddress, buf.count)
    }
  }

  func urlSession(
    _ session: URLSession, task: URLSessionTask,
    willPerformHTTPRedirection response: HTTPURLResponse, newRequest request: URLRequest,
    completionHandler: @escaping (URLRequest?) -> Void
  ) {
    lock.lock()
    let entry = byTaskID[task.taskIdentifier]
    lock.unlock()
    if let entry, !entry.cancelled {
      entry.redirectResponse = response
    }
    completionHandler(nil)
  }

  func urlSession(_ session: URLSession, dataTask: URLSessionDataTask, didReceive data: Data) {
    lock.lock()
    let entry = byTaskID[dataTask.taskIdentifier]
    lock.unlock()
    guard let entry, !entry.cancelled else {
      dataTask.cancel()
      return
    }
    if entry.body == nil {
      entry.body = data
    } else {
      entry.body!.append(data)
    }
  }

  func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
    lock.lock()
    let entry = byTaskID.removeValue(forKey: task.taskIdentifier)
    if let entry {
      byID.removeValue(forKey: entry.id)
      entry.timer?.cancel()
      entry.timer = nil
    }
    let isClosed = closed
    let timedOut = entry?.timedOut ?? false
    let cancelled = entry?.cancelled ?? true
    lock.unlock()

    guard let entry, !cancelled, !isClosed else { return }
    if timedOut {
      deliverFailure(id: entry.id, message: "The request timed out.")
      return
    }
    if let error {
      deliverFailure(id: entry.id, message: error.localizedDescription)
      return
    }
    guard let http = entry.redirectResponse ?? (task.response as? HTTPURLResponse) else {
      deliverFailure(id: entry.id, message: "non-HTTP response")
      return
    }
    let status = UInt16(clamping: http.statusCode)
    let headers = encodeHeaders(http.allHeaderFields)
    let body = entry.body ?? Data()
    headers.withUnsafeBufferPointer { hBuf in
      body.withUnsafeBytes { bBuf in
        complete(
          context, entry.id, true, status,
          hBuf.baseAddress, hBuf.count,
          bBuf.bindMemory(to: UInt8.self).baseAddress, bBuf.count)
      }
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
}

private func readU32(_ buf: UnsafeBufferPointer<UInt8>, _ at: inout Int) -> Int? {
  guard at + 4 <= buf.count else { return nil }
  let v =
    UInt32(buf[at])
    | (UInt32(buf[at + 1]) << 8)
    | (UInt32(buf[at + 2]) << 16)
    | (UInt32(buf[at + 3]) << 24)
  at += 4
  return Int(v)
}

private func readString(_ buf: UnsafeBufferPointer<UInt8>, _ at: inout Int) -> String? {
  guard let len = readU32(buf, &at), at + len <= buf.count else { return nil }
  let slice = UnsafeBufferPointer(start: buf.baseAddress?.advanced(by: at), count: len)
  at += len
  return String(decoding: slice, as: UTF8.self)
}

private func decodeHead(
  _ buf: UnsafeBufferPointer<UInt8>
) -> (url: String, method: String, headers: [(String, String)])? {
  var at = 0
  guard let url = readString(buf, &at),
    let method = readString(buf, &at),
    let count = readU32(buf, &at)
  else {
    return nil
  }
  var headers: [(String, String)] = []
  headers.reserveCapacity(count)
  for _ in 0..<count {
    guard let name = readString(buf, &at), let value = readString(buf, &at) else { return nil }
    headers.append((name, value))
  }
  return at == buf.count ? (url, method, headers) : nil
}

private func appendU32(_ value: UInt32, to out: inout [UInt8]) {
  out.append(UInt8(truncatingIfNeeded: value))
  out.append(UInt8(truncatingIfNeeded: value >> 8))
  out.append(UInt8(truncatingIfNeeded: value >> 16))
  out.append(UInt8(truncatingIfNeeded: value >> 24))
}

private func encodeHeaders(_ fields: [AnyHashable: Any]) -> [UInt8] {
  var out: [UInt8] = [0, 0, 0, 0]
  out.reserveCapacity(4 + fields.count * 40)
  var count: UInt32 = 0
  for (k, v) in fields {
    guard let name = k as? String, let value = v as? String else { continue }
    let nu = name.utf8
    let vu = value.utf8
    appendU32(UInt32(nu.count), to: &out)
    out.append(contentsOf: nu)
    appendU32(UInt32(vu.count), to: &out)
    out.append(contentsOf: vu)
    count += 1
  }
  out[0] = UInt8(truncatingIfNeeded: count)
  out[1] = UInt8(truncatingIfNeeded: count >> 8)
  out[2] = UInt8(truncatingIfNeeded: count >> 16)
  out[3] = UInt8(truncatingIfNeeded: count >> 24)
  return out
}

func openLibraryHTTP(
  _ context: UnsafeMutableRawPointer?,
  _ complete: LibraryHttpPool.Complete?,
  _ release: LibraryHttpPool.Release?
) -> UnsafeMutableRawPointer? {
  guard let complete, let release else { return nil }
  let pool = LibraryHttpPool(context: context, complete: complete, release: release)
  return Unmanaged.passRetained(pool).toOpaque()
}

func startLibraryHTTP(
  _ poolPtr: UnsafeMutableRawPointer?,
  _ id: UInt64,
  _ head: UnsafePointer<UInt8>?,
  _ headLen: Int,
  _ body: UnsafePointer<UInt8>?,
  _ bodyLen: Int,
  _ timeoutKind: UInt8,
  _ timeoutMs: UInt64
) {
  guard let poolPtr else { return }
  let pool = Unmanaged<LibraryHttpPool>.fromOpaque(poolPtr).takeUnretainedValue()
  let headBuf = UnsafeBufferPointer(start: head, count: headLen)
  let bodyBuf = UnsafeBufferPointer(start: body, count: bodyLen)
  pool.start(id: id, head: headBuf, body: bodyBuf, timeoutKind: timeoutKind, timeoutMs: timeoutMs)
}

func cancelLibraryHTTP(_ poolPtr: UnsafeMutableRawPointer?, _ id: UInt64) {
  guard let poolPtr else { return }
  let pool = Unmanaged<LibraryHttpPool>.fromOpaque(poolPtr).takeUnretainedValue()
  pool.cancel(id: id)
}

func closeLibraryHTTP(_ poolPtr: UnsafeMutableRawPointer?) {
  guard let poolPtr else { return }
  let pool = Unmanaged<LibraryHttpPool>.fromOpaque(poolPtr).takeRetainedValue()
  pool.close()
}

func installLibraryHTTP(_ worker: UnsafeMutableRawPointer) -> Bool {
  exact_library_http_install(
    worker, openLibraryHTTP, startLibraryHTTP, cancelLibraryHTTP, closeLibraryHTTP)
}
