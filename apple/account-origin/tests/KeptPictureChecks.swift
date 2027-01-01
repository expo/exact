import Foundation

func checkKeptPictures(
  _ tasks: AccountOriginTasks, _ store: SourcePictures, _ raw: UnsafeMutableRawPointer, _ png: Data
) throws {
  let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
  defer { try? FileManager.default.removeItem(at: root) }
  let address = "https://photos.example/thumb"
  let url = URL(string: address)!
  let session = URLSession(configuration: .ephemeral)
  defer { session.invalidateAndCancel() }
  var source = "thumb"
  var refresh = false
  var live = true
  func open(_ id: String) -> KeptPictures {
    let cache = KeptPictures(sources: ["thumb", "cover"], root: root) { _, context, read in
      if live {
        Array(source.utf8).withUnsafeBufferPointer {
          read(context, $0.baseAddress, $0.count, refresh, 0)
        }
      }
    }
    cache.observe(Data(id.utf8), version: 0, clear: false)
    return cache
  }
  let cache = open("one")
  let decode = store.receive(raw)!
  func missed(_ request: KeptPictures.Request) -> Bool {
    request.lookup(address, decode: decode) == nil
  }
  func response(_ headers: [String: String] = [:], status: Int = 200) -> HTTPURLResponse {
    HTTPURLResponse(url: url, statusCode: status, httpVersion: nil, headerFields: headers)!
  }
  func hold(_ request: KeptPictures.Request) -> URLSessionDataTask {
    precondition(missed(request))
    let task = tasks.admit(91, raw, picture: decode) { session.dataTask(with: url) }!
    tasks.flight.withLock { $0.pending[ObjectIdentifier(task)]?.kept = request }
    return task
  }
  func release(_ task: URLSessionDataTask, _ response: HTTPURLResponse, _ data: Data) {
    tasks.urlSession(session, dataTask: task, didReceive: response) { _ in }
    tasks.urlSession(session, dataTask: task, didReceive: data)
    tasks.urlSession(session, task: task, didCompleteWithError: nil)
    task.cancel()
  }
  for rejected in [
    response(["Cache-Control": "private, No-Store"]),
    response(["Cache-Control": "no-cache=\"X\""]),
    response(["Cache-Control": "Max-Age = \"00\""]),
    response(["Vary": "Accept-Encoding, Authorization"]),
    response(status: 206), response(status: 403),
  ] {
    release(hold(cache.request(raw)!), rejected, png)
  }
  release(hold(cache.request(raw)!), response(), Data([1]))
  let held = hold(cache.request(raw)!)
  cache.observe(Data("two".utf8), version: 0, clear: false)
  cache.observe(Data("one".utf8), version: 0, clear: false)
  release(held, response(), png)
  let cancelled = hold(cache.request(raw)!)
  live = false
  release(cancelled, response(), png)
  live = true
  release(hold(cache.request(raw)!), response(["Vary": "Accept-Encoding"]), png)
  precondition(!missed(open("one").request(raw)!))
  precondition(missed(open("two").request(raw)!))
  source = "ignored"
  precondition(cache.request(raw) == nil)
  source = "cover"
  precondition(missed(cache.request(raw)!))
  source = "thumb"
  precondition(cache.request(raw)!.lookup(address + "?v=2", decode: decode) == nil)
  let folder = try FileManager.default.contentsOfDirectory(
    at: root, includingPropertiesForKeys: nil
  ).first!
  let file = try FileManager.default.contentsOfDirectory(
    at: folder, includingPropertiesForKeys: nil
  ).first!
  try Data([1]).write(to: folder.appendingPathComponent("next"))
  for data in [Data([1]), Data(repeating: 7, count: png.count + 32)] {
    try data.write(to: file)
    let again = open("one")
    release(hold(again.request(raw)!), response(), png)
    precondition(!missed(again.request(raw)!))
  }
  precondition(!FileManager.default.fileExists(atPath: folder.appendingPathComponent("next").path))
  refresh = true
  release(hold(cache.request(raw)!), response(["Cache-Control": "no-store"]), png)
  refresh = false
  let other = open("one")
  let pending = hold(other.request(raw)!)
  release(hold(cache.request(raw)!), response(), png)
  cache.observe(Data(), version: 0, clear: false)
  precondition(cache.request(raw) == nil)
  cache.observe(Data("one".utf8), version: 0, clear: false)
  precondition(missed(cache.request(raw)!))
  release(pending, response(), png)
  precondition(missed(open("one").request(raw)!))

  // Count actual entries at the two limits. Sparse files stand in for large replies.
  let manager = FileManager.default
  let active = try manager.contentsOfDirectory(at: root, includingPropertiesForKeys: nil)
    .first { UUID(uuidString: $0.lastPathComponent) != nil }!
  func fill(_ count: Int, bytes: Int) throws {
    for i in 0..<count {
      let path = active.appendingPathComponent(String(format: "%064x", i))
      try Data([0]).write(to: path)
      let handle = try FileHandle(forWritingTo: path)
      try handle.truncate(atOffset: UInt64(32 + bytes))
      try handle.close()
      if i == 0 {
        try manager.setAttributes(
          [.modificationDate: Date(timeIntervalSince1970: 1)], ofItemAtPath: path.path)
      }
    }
  }
  func files() throws -> [URL] {
    try manager.contentsOfDirectory(at: active, includingPropertiesForKeys: nil)
  }
  for (count, bytes) in [(4096, 1), (8, 16 << 20)] {
    try fill(count, bytes: bytes)
    let window = open("one")
    release(hold(window.request(raw)!), response(), png)
    let saved = try files()
    precondition(saved.count == count)
    precondition(!saved.contains { $0.lastPathComponent == String(repeating: "0", count: 64) })
    precondition(!missed(open("one").request(raw)!))
    for path in saved { try manager.removeItem(at: path) }
  }
}
