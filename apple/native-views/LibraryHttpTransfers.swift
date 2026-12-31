import Foundation

// Background URLSession transfer manager surviving suspension and relaunch for compiled app code
// on Apple hosts (LLP 1279, step 5b).
//
// Each session owns its background transfer manager and persists a JSON manifest in cachesDir so
// transfers can be discovered again after a cold relaunch (P12).

final class LibraryBackgroundTransferManager: NSObject, URLSessionDownloadDelegate,
  URLSessionDataDelegate, @unchecked Sendable
{
  typealias OnUpdate =
    @convention(c) (UnsafeMutableRawPointer?, UnsafePointer<UInt8>?, Int) -> Void
  typealias Release = @convention(c) (UnsafeMutableRawPointer?) -> Void

  struct Record: Codable {
    var id: String
    var direction: String
    var method: String
    var url: String
    var filePath: String
    var state: String
    var bytesDone: UInt64
    var bytesTotal: UInt64?
    var status: UInt16?
    var error: String?
  }

  struct UpdatePayload: Codable {
    var id: String
    var kind: String
    var bytesDone: UInt64
    var bytesTotal: UInt64?
    var status: UInt16?
    var error: String?
  }

  private let lock = NSLock()
  private let storeURL: URL
  private let context: UnsafeMutableRawPointer?
  private let onUpdate: OnUpdate
  private let releaseContext: Release
  private var session: URLSession!
  private var records: [String: Record] = [:]
  private var tasksById: [String: URLSessionTask] = [:]
  private var completionHandler: (() -> Void)?
  private var released = false

  init(
    identifier: String,
    storeDir: String,
    context: UnsafeMutableRawPointer?,
    onUpdate: @escaping OnUpdate,
    release: @escaping Release
  ) {
    let dir = URL(fileURLWithPath: storeDir)
    try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    self.storeURL = dir.appendingPathComponent("exact-bg-transfers.json")
    self.context = context
    self.onUpdate = onUpdate
    self.releaseContext = release
    super.init()

    if let data = try? Data(contentsOf: storeURL),
      let saved = try? JSONDecoder().decode([Record].self, from: data)
    {
      for rec in saved {
        records[rec.id] = rec
      }
    }

    let config = URLSessionConfiguration.background(withIdentifier: identifier)
    config.sessionSendsLaunchEvents = true
    config.isDiscretionary = false
    config.httpCookieStorage = nil
    config.urlCache = nil
    let q = OperationQueue()
    q.name = "exact.library.bg.transfers"
    q.qualityOfService = .utility
    q.maxConcurrentOperationCount = 1
    self.session = URLSession(configuration: config, delegate: self, delegateQueue: q)

    // Reattach any system-managed tasks that survived suspension / relaunch.
    let sem = DispatchSemaphore(value: 0)
    self.session.getAllTasks { [weak self] tasks in
      guard let self else {
        sem.signal()
        return
      }
      self.lock.lock()
      for task in tasks {
        if let id = task.taskDescription, !id.isEmpty {
          self.tasksById[id] = task
          if var rec = self.records[id], rec.state == "queued" || rec.state == "running" {
            rec.state = "running"
            rec.bytesDone = UInt64(max(0, task.countOfBytesReceived + task.countOfBytesSent))
            self.records[id] = rec
          }
        }
      }
      self.persistLocked()
      self.lock.unlock()
      sem.signal()
    }
    _ = sem.wait(timeout: .now() + .seconds(2))
  }

  func setBackgroundCompletionHandler(_ handler: @escaping () -> Void) {
    lock.lock()
    completionHandler = handler
    lock.unlock()
  }

  private func persistLocked() {
    let list = records.values.sorted { $0.id < $1.id }
    if let data = try? JSONEncoder().encode(list) {
      try? data.write(to: storeURL, options: .atomic)
    }
  }

  private func emitUpdate(_ payload: UpdatePayload) {
    guard let data = try? JSONEncoder().encode(payload) else { return }
    data.withUnsafeBytes { raw in
      onUpdate(context, raw.bindMemory(to: UInt8.self).baseAddress, raw.count)
    }
  }

  enum StartOutcome {
    case ok(Data)
    case err(String)
  }

  func start(
    id: String,
    direction: String,
    method: String,
    url urlStr: String,
    headers: [(String, String)],
    filePath: String
  ) -> StartOutcome {
    guard let url = URL(string: urlStr) else {
      return .err("invalid URL: \(urlStr)")
    }
    var req = URLRequest(url: url)
    req.httpMethod = method
    req.cachePolicy = .reloadIgnoringLocalCacheData
    req.httpShouldHandleCookies = false
    for (k, v) in headers {
      req.addValue(v, forHTTPHeaderField: k)
    }

    let task: URLSessionTask
    var bytesTotal: UInt64?
    if direction == "upload" {
      let fileURL = URL(fileURLWithPath: filePath)
      guard FileManager.default.fileExists(atPath: filePath) else {
        return .err("upload file does not exist: \(filePath)")
      }
      if let attrs = try? FileManager.default.attributesOfItem(atPath: filePath),
        let size = (attrs[.size] as? NSNumber)?.uint64Value
      {
        bytesTotal = size
      }
      task = session.uploadTask(with: req, fromFile: fileURL)
    } else {
      task = session.downloadTask(with: req)
    }
    task.taskDescription = id

    let rec = Record(
      id: id,
      direction: direction,
      method: method,
      url: urlStr,
      filePath: filePath,
      state: "running",
      bytesDone: 0,
      bytesTotal: bytesTotal,
      status: nil,
      error: nil)
    lock.lock()
    records[id] = rec
    tasksById[id] = task
    persistLocked()
    lock.unlock()
    task.resume()
    guard let json = try? JSONEncoder().encode(rec) else {
      return .err("failed to encode transfer record")
    }
    return .ok(json)
  }

  func listJSON() -> Data {
    lock.lock()
    let list = records.values.sorted { $0.id < $1.id }
    lock.unlock()
    return (try? JSONEncoder().encode(list)) ?? Data("[]".utf8)
  }

  func statusJSON(id: String) -> Data? {
    lock.lock()
    let rec = records[id]
    lock.unlock()
    guard let rec else { return nil }
    return try? JSONEncoder().encode(rec)
  }

  func cancel(id: String) -> Bool {
    lock.lock()
    guard var rec = records[id] else {
      lock.unlock()
      return false
    }
    let task = tasksById.removeValue(forKey: id)
    if rec.state == "queued" || rec.state == "running" {
      rec.state = "cancelled"
      records[id] = rec
      persistLocked()
    }
    lock.unlock()
    task?.cancel()
    emitUpdate(
      UpdatePayload(
        id: id, kind: "cancelled", bytesDone: rec.bytesDone, bytesTotal: rec.bytesTotal,
        status: nil, error: nil))
    return true
  }

  func close() {
    session.finishTasksAndInvalidate()
  }

  func urlSession(
    _ session: URLSession, downloadTask: URLSessionDownloadTask,
    didWriteData bytesWritten: Int64, totalBytesWritten: Int64, totalBytesExpectedToWrite: Int64
  ) {
    guard let id = downloadTask.taskDescription else { return }
    let done = UInt64(max(0, totalBytesWritten))
    let total: UInt64? = totalBytesExpectedToWrite > 0 ? UInt64(totalBytesExpectedToWrite) : nil
    lock.lock()
    if var rec = records[id] {
      rec.bytesDone = done
      rec.bytesTotal = total
      records[id] = rec
    }
    lock.unlock()
    emitUpdate(
      UpdatePayload(
        id: id, kind: "progress", bytesDone: done, bytesTotal: total, status: nil, error: nil))
  }

  func urlSession(
    _ session: URLSession, task: URLSessionTask,
    didSendBodyData bytesSent: Int64, totalBytesSent: Int64, totalBytesExpectedToSend: Int64
  ) {
    guard let id = task.taskDescription else { return }
    let done = UInt64(max(0, totalBytesSent))
    let total: UInt64? = totalBytesExpectedToSend > 0 ? UInt64(totalBytesExpectedToSend) : nil
    lock.lock()
    if var rec = records[id] {
      rec.bytesDone = done
      rec.bytesTotal = total
      records[id] = rec
    }
    lock.unlock()
    emitUpdate(
      UpdatePayload(
        id: id, kind: "progress", bytesDone: done, bytesTotal: total, status: nil, error: nil))
  }

  func urlSession(
    _ session: URLSession, downloadTask: URLSessionDownloadTask,
    didFinishDownloadingTo location: URL
  ) {
    guard let id = downloadTask.taskDescription else { return }
    let status = (downloadTask.response as? HTTPURLResponse)?.statusCode ?? 200
    lock.lock()
    guard let rec = records[id] else {
      lock.unlock()
      return
    }
    let destPath = rec.filePath
    lock.unlock()

    var moveErr: String?
    var size: UInt64 = 0
    if (200..<300).contains(status) {
      let destURL = URL(fileURLWithPath: destPath)
      do {
        try FileManager.default.createDirectory(
          at: destURL.deletingLastPathComponent(), withIntermediateDirectories: true)
        if FileManager.default.fileExists(atPath: destPath) {
          _ = try FileManager.default.replaceItemAt(destURL, withItemAt: location)
        } else {
          try FileManager.default.moveItem(at: location, to: destURL)
        }
        if let attrs = try? FileManager.default.attributesOfItem(atPath: destPath),
          let n = (attrs[.size] as? NSNumber)?.uint64Value
        {
          size = n
        }
      } catch {
        moveErr = "cannot save background download: \(error.localizedDescription)"
      }
    }
    lock.lock()
    if var cur = records[id] {
      cur.status = UInt16(clamping: status)
      cur.bytesDone = size
      if let moveErr {
        cur.state = "failed"
        cur.error = moveErr
      } else {
        cur.state = "completed"
      }
      records[id] = cur
      persistLocked()
    }
    lock.unlock()
  }

  func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
    guard let id = task.taskDescription else { return }
    lock.lock()
    tasksById.removeValue(forKey: id)
    guard var rec = records[id] else {
      lock.unlock()
      return
    }
    if rec.state == "cancelled" {
      lock.unlock()
      return
    }
    let update: UpdatePayload
    if let error {
      rec.state = "failed"
      rec.error = error.localizedDescription
      update = UpdatePayload(
        id: id, kind: "failed", bytesDone: rec.bytesDone, bytesTotal: rec.bytesTotal,
        status: rec.status, error: rec.error)
    } else if rec.state == "failed" {
      update = UpdatePayload(
        id: id, kind: "failed", bytesDone: rec.bytesDone, bytesTotal: rec.bytesTotal,
        status: rec.status, error: rec.error)
    } else {
      let status = UInt16(
        clamping: (task.response as? HTTPURLResponse)?.statusCode ?? Int(rec.status ?? 200))
      rec.state = "completed"
      rec.status = status
      if rec.direction == "upload" {
        rec.bytesDone = max(rec.bytesDone, UInt64(max(0, task.countOfBytesSent)))
      }
      update = UpdatePayload(
        id: id, kind: "completed", bytesDone: rec.bytesDone, bytesTotal: rec.bytesTotal,
        status: status, error: nil)
    }
    records[id] = rec
    persistLocked()
    lock.unlock()
    emitUpdate(update)
  }

  func urlSessionDidFinishEvents(forBackgroundURLSession session: URLSession) {
    lock.lock()
    let handler = completionHandler
    completionHandler = nil
    lock.unlock()
    if let handler {
      DispatchQueue.main.async { handler() }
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

// MARK: - Background transfer C FFI entry points

func openLibraryTransfers(
  _ idPtr: UnsafePointer<UInt8>?, _ idLen: Int,
  _ dirPtr: UnsafePointer<UInt8>?, _ dirLen: Int,
  _ context: UnsafeMutableRawPointer?,
  _ onUpdate: LibraryBackgroundTransferManager.OnUpdate?,
  _ release: LibraryBackgroundTransferManager.Release?
) -> UnsafeMutableRawPointer? {
  guard let onUpdate, let release else { return nil }
  let identifier =
    idPtr != nil && idLen > 0
    ? String(decoding: UnsafeBufferPointer(start: idPtr, count: idLen), as: UTF8.self)
    : "exact.app.transfers.\(Bundle.main.bundleIdentifier ?? "app")"
  let storeDir =
    dirPtr != nil && dirLen > 0
    ? String(decoding: UnsafeBufferPointer(start: dirPtr, count: dirLen), as: UTF8.self)
    : FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask).first?.path
      ?? NSTemporaryDirectory()
  let mgr = LibraryBackgroundTransferManager(
    identifier: identifier, storeDir: storeDir, context: context,
    onUpdate: onUpdate, release: release)
  return Unmanaged.passRetained(mgr).toOpaque()
}

func startLibraryTransfer(
  _ mgrPtr: UnsafeMutableRawPointer?,
  _ specPtr: UnsafePointer<UInt8>?, _ specLen: Int,
  _ outCtx: UnsafeMutableRawPointer?,
  _ outCb: (@convention(c) (UnsafeMutableRawPointer?, Bool, UnsafePointer<UInt8>?, Int) -> Void)?
) {
  guard let mgrPtr, let outCb else { return }
  let mgr = Unmanaged<LibraryBackgroundTransferManager>.fromOpaque(mgrPtr).takeUnretainedValue()
  let buf = UnsafeBufferPointer(start: specPtr, count: specLen)
  var at = 0
  guard let id = readString(buf, &at),
    let direction = readString(buf, &at),
    let method = readString(buf, &at),
    let url = readString(buf, &at),
    let filePath = readString(buf, &at),
    let hCount = readU32(buf, &at)
  else {
    let msg = Array("malformed transfer spec".utf8)
    msg.withUnsafeBufferPointer { outCb(outCtx, false, $0.baseAddress, $0.count) }
    return
  }
  var headers: [(String, String)] = []
  headers.reserveCapacity(hCount)
  for _ in 0..<hCount {
    guard let k = readString(buf, &at), let v = readString(buf, &at) else {
      let msg = Array("malformed transfer headers".utf8)
      msg.withUnsafeBufferPointer { outCb(outCtx, false, $0.baseAddress, $0.count) }
      return
    }
    headers.append((k, v))
  }
  switch mgr.start(
    id: id, direction: direction, method: method, url: url, headers: headers, filePath: filePath)
  {
  case .ok(let json):
    json.withUnsafeBytes { raw in
      outCb(outCtx, true, raw.bindMemory(to: UInt8.self).baseAddress, raw.count)
    }
  case .err(let msg):
    let bytes = Array(msg.utf8)
    bytes.withUnsafeBufferPointer { outCb(outCtx, false, $0.baseAddress, $0.count) }
  }
}

func listLibraryTransfers(
  _ mgrPtr: UnsafeMutableRawPointer?,
  _ outCtx: UnsafeMutableRawPointer?,
  _ outCb: (@convention(c) (UnsafeMutableRawPointer?, Bool, UnsafePointer<UInt8>?, Int) -> Void)?
) {
  guard let mgrPtr, let outCb else { return }
  let mgr = Unmanaged<LibraryBackgroundTransferManager>.fromOpaque(mgrPtr).takeUnretainedValue()
  let json = mgr.listJSON()
  json.withUnsafeBytes { raw in
    outCb(outCtx, true, raw.bindMemory(to: UInt8.self).baseAddress, raw.count)
  }
}

func statusLibraryTransfer(
  _ mgrPtr: UnsafeMutableRawPointer?,
  _ idPtr: UnsafePointer<UInt8>?, _ idLen: Int,
  _ outCtx: UnsafeMutableRawPointer?,
  _ outCb: (@convention(c) (UnsafeMutableRawPointer?, Bool, UnsafePointer<UInt8>?, Int) -> Void)?
) {
  guard let mgrPtr, let outCb else { return }
  let mgr = Unmanaged<LibraryBackgroundTransferManager>.fromOpaque(mgrPtr).takeUnretainedValue()
  let id = String(decoding: UnsafeBufferPointer(start: idPtr, count: idLen), as: UTF8.self)
  if let json = mgr.statusJSON(id: id) {
    json.withUnsafeBytes { raw in
      outCb(outCtx, true, raw.bindMemory(to: UInt8.self).baseAddress, raw.count)
    }
  } else {
    outCb(outCtx, true, nil, 0)
  }
}

func cancelLibraryTransfer(
  _ mgrPtr: UnsafeMutableRawPointer?,
  _ idPtr: UnsafePointer<UInt8>?, _ idLen: Int
) -> Bool {
  guard let mgrPtr else { return false }
  let mgr = Unmanaged<LibraryBackgroundTransferManager>.fromOpaque(mgrPtr).takeUnretainedValue()
  let id = String(decoding: UnsafeBufferPointer(start: idPtr, count: idLen), as: UTF8.self)
  return mgr.cancel(id: id)
}

func closeLibraryTransfers(_ mgrPtr: UnsafeMutableRawPointer?) {
  guard let mgrPtr else { return }
  Unmanaged<LibraryBackgroundTransferManager>.fromOpaque(mgrPtr).takeRetainedValue().close()
}
