import Foundation

struct Outcome {
  var status: Int = 0
  var failure: Int = 0
  var failed = false
}
protocol WriteClient: AnyObject {
  func send(_ url: String, _ method: String, _ body: Data) -> Outcome
  func close()
}
final class CarrierClient: WriteClient {
  let boundary = CarrierBoundary()
  let queue = DispatchQueue(label: "failed.write.engine")
  let carrier: URLCarrier
  init() {
    carrier = URLCarrier(queue: queue)
    carrier.attach(session: Unmanaged.passUnretained(boundary).toOpaque(), changed: {})
  }
  func send(_ url: String, _ method: String, _ body: Data) -> Outcome {
    queue.sync {
      boundary.next = Unmanaged.passRetained(CarrierCall(url, method, body)).toOpaque()
      carrier.pump()
    }
    precondition(boundary.done.wait(timeout: .now() + 15) == .success, "carrier timed out")
    return Outcome(
      status: Int(boundary.answer.status), failure: Int(boundary.answer.kind),
      failed: boundary.answer.status == 0)
  }
  func close() { queue.sync { carrier.close() } }
}
final class AccountClient: WriteClient {
  let done = DispatchSemaphore(value: 0)
  var outcome = Outcome()
  var carrier: AccountOriginCarrier!
  var id: UInt64 = 0
  let streaming: Bool
  init(streaming: Bool = false) {
    self.streaming = streaming
    let entries = AccountOriginEntries(
      begin: { _, _ in UnsafeMutableRawPointer(bitPattern: 1)! }, pump: { _ in false },
      mount: { _ in 0 }, view: { _ in nil }, refused: { _ in nil }, protectedData: { _ in },
      deadline: { _ in UInt64.max }, free: { _ in }, authorized: { _, _, _, _ in },
      answered: { [unowned self] _, status, _, _ in
        outcome = Outcome(
          status: max(0, Int(status)), failure: status < 0 ? Int(-status) : 0, failed: status < 0)
        done.signal()
      }, bodyCeiling: 1_048_576)
    carrier = AccountOriginCarrier(
      configuration: AccountOriginCarrier.configuration(), entries: entries, hop: { $0() })
  }
  func send(_ url: String, _ method: String, _ body: Data) -> Outcome {
    id += 1
    carrier.send(
      method, url, Data(), body, id,
      streaming ? UnsafeMutableRawPointer(bitPattern: 2) : nil)
    precondition(done.wait(timeout: .now() + 15) == .success, "account timed out")
    return outcome
  }
  func close() { carrier.close() }
}
final class HopClient: WriteClient {
  let done = DispatchSemaphore(value: 0)
  var outcome = Outcome()
  let file: Bool
  init(file: Bool = false) { self.file = file }
  func send(_ url: String, _ method: String, _ body: Data) -> Outcome {
    outcome = Outcome()
    let callback: HttpHop.Event = { out, kind, status, _, _ in
      let client = Unmanaged<HopClient>.fromOpaque(out!).takeUnretainedValue()
      if kind == 0 { client.outcome.status = Int(status) }
      if kind == 3 {
        client.outcome.failure = 1
        client.outcome.failed = true
      }
      if kind == 2 || kind == 3 { client.done.signal() }
      return true
    }
    let head = [url, method, "0"]
    let path = URL(fileURLWithPath: NSTemporaryDirectory()).appendingPathComponent(
      UUID().uuidString)
    let task: URLSessionDataTask
    let useFile = file && !url.hasSuffix("/warm")
    if useFile {
      try! body.write(to: path)
      let hop = HttpUpload(
        file: try! FileHandle(forReadingFrom: path), part: 0..<Int64(body.count),
        out: Unmanaged.passUnretained(self).toOpaque(), event: callback)
      task = hop.start(head: head)!
    } else {
      task = HttpHop(out: Unmanaged.passUnretained(self).toOpaque(), event: callback).start(
        head: head, body: body)!
    }
    task.resume()
    precondition(done.wait(timeout: .now() + 15) == .success, "app.ts timed out")
    if useFile { try! FileManager.default.removeItem(at: path) }
    return outcome
  }
  func close() {}
}
final class LibraryClient: WriteClient {
  let done = DispatchSemaphore(value: 0)
  var outcome = Outcome()
  var pool: LibraryHttpPool!
  var id: UInt64 = 0
  let kind: UInt8
  let uploadLock = NSLock()
  var upload = Data()
  init(kind: UInt8 = 1) {
    self.kind = kind
    pool = LibraryHttpPool(
      context: Unmanaged.passUnretained(self).toOpaque(),
      onEvent: { out, id, event, status, _, _, extra in
        let client = Unmanaged<LibraryClient>.fromOpaque(out!).takeUnretainedValue()
        if event == 1 { client.outcome.status = Int(status) }
        if event == 5 {
          client.outcome.failure = Int(status)
          client.outcome.failed = true
        }
        if event == 3 {
          let body = client.uploadLock.withLock { client.upload }
          body.withUnsafeBytes { bytes in
            client.pool.pushBody(id: id, data: bytes.bindMemory(to: UInt8.self), eof: true)
          }
        }
        if event == 5 || (event == 2 && extra == 1) { client.done.signal() }
      }, release: { _ in })
  }
  func send(_ url: String, _ method: String, _ body: Data) -> Outcome {
    outcome = Outcome()
    id += 1
    uploadLock.withLock { upload = body }
    let path = URL(fileURLWithPath: NSTemporaryDirectory()).appendingPathComponent(
      UUID().uuidString)
    let bodyKind: UInt8 = url.hasSuffix("/warm") ? 0 : kind
    if bodyKind == 3 { try! body.write(to: path) }
    let passed = bodyKind == 3 ? Data(path.path.utf8) : body
    var head = Data()
    for text in [url, method] {
      let bytes = Data(text.utf8)
      withUnsafeBytes(of: UInt32(bytes.count).littleEndian) { head.append(contentsOf: $0) }
      head.append(bytes)
    }
    head.append(contentsOf: [0, 0, 0, 0])
    head.withUnsafeBytes { head in
      passed.withUnsafeBytes { body in
        pool.start(
          id: id, head: head.bindMemory(to: UInt8.self), bodyKind: bodyKind,
          body: body.bindMemory(to: UInt8.self), bodyStart: 0, bodyLenOpt: -1, destKind: 0,
          destPathBuf: UnsafeBufferPointer(start: nil, count: 0),
          timeoutKind: 0, timeoutMs: 0)
      }
    }
    precondition(done.wait(timeout: .now() + 15) == .success, "compiled app timed out")
    if bodyKind == 3 { try! FileManager.default.removeItem(at: path) }
    return outcome
  }
  func close() { pool.close() }
}
