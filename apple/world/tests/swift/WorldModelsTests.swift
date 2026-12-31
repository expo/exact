import Foundation

private final class BundleBytes {
  var data = Data()
}

func exact_world_model_begin(
  _ canvas: OpaquePointer, _ place: UnsafePointer<UInt8>?, _ count: Int, _ limit: Int
) -> OpaquePointer? {
  precondition(limit == 96 << 20)
  let name = String(decoding: UnsafeBufferPointer(start: place, count: count), as: UTF8.self)
  precondition(["stage", "other"].contains(name))
  return OpaquePointer(Unmanaged.passRetained(BundleBytes()).toOpaque())
}

private func bytes(_ handle: OpaquePointer) -> Unmanaged<BundleBytes> {
  Unmanaged.fromOpaque(UnsafeRawPointer(handle))
}

func exact_world_model_cancel(_ handle: OpaquePointer) {
  bytes(handle).release()
}

func exact_world_model_append(_ handle: OpaquePointer, _ chunk: UnsafePointer<UInt8>?, _ count: Int)
  -> Bool
{
  let file = bytes(handle).takeUnretainedValue()
  file.data.append(chunk!, count: count)
  return file.data.count <= 3
}

func exact_world_model_finish(
  _ handle: OpaquePointer, _ load: Bool, _ context: UInt,
  _ answer: (UInt, Bool, UnsafePointer<UInt8>?, Int) -> Void
) {
  precondition(!Thread.isMainThread)
  let file = bytes(handle).takeRetainedValue()
  precondition(file.data == (load ? Data([1, 2, 3]) : Data()))
  answer(context, load, nil, 0)
}

private final class Download: URLProtocol {
  override class func canInit(with request: URLRequest) -> Bool { true }
  override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
  override func startLoading() {
    let url = request.url!
    if url.path == "/slow" {
      NotificationCenter.default.post(name: .init("started"), object: nil)
      return
    }
    client!.urlProtocol(
      self,
      didReceive: HTTPURLResponse(
        url: url, statusCode: url.path == "/missing" ? 404 : 200, httpVersion: nil,
        headerFields: nil)!, cacheStoragePolicy: .notAllowed)
    client!.urlProtocol(self, didLoad: Data([1, 2]))
    client!.urlProtocol(self, didLoad: url.path == "/large" ? Data([3, 4]) : Data([3]))
    client!.urlProtocolDidFinishLoading(self)
  }
  override func stopLoading() {
    if request.url!.path == "/slow" {
      NotificationCenter.default.post(name: .init("stopped"), object: nil)
    }
  }
}

@main struct WorldModelsTests {
  @MainActor static func main() async {
    DispatchQueue.global().asyncAfter(deadline: .now() + 10) { exit(1) }
    let config = URLSessionConfiguration.ephemeral
    config.protocolClasses = [Download.self]
    let models = WorldModels(configuration: config)
    let canvas = OpaquePointer(bitPattern: 1)!
    func send(_ path: String?, _ answer: @escaping (Bool, String?) -> Void) {
      models.send(
        canvas, place: "stage", url: path.map { URL(string: "https://example.org/" + $0)! },
        answer: answer)
    }
    for path in ["large", "missing", "good"] {
      await withCheckedContinuation { done in
        send(path) { shown, error in
          precondition(shown == (path == "good") && (error == nil) == shown)
          done.resume()
        }
      }
    }
    models.send(canvas, place: "stage", url: URL(string: "file:///preview.model")!) { _, error in
      precondition(error?.contains("HTTPS") == true)
    }
    for action in ["good", "clear", "close"] {
      let started = NotificationCenter.default.notifications(named: .init("started"))
        .makeAsyncIterator()
      let stopped = NotificationCenter.default.notifications(named: .init("stopped"))
        .makeAsyncIterator()
      var cancelled = 0
      send("slow") { _, error in
        precondition(error != nil)
        cancelled += 1
      }
      _ = await started.next()
      if action == "close" {
        let slow = URL(string: "https://example.org/slow")!
        models.send(canvas, place: "other", url: slow) { _, error in
          precondition(error != nil)
          cancelled += 1
        }
        _ = await started.next()
        models.send(canvas, place: "third", url: slow) { _, error in
          precondition(error?.contains("Wait") == true)
        }
        models.close()
        _ = await stopped.next()
      } else {
        await withCheckedContinuation { done in
          send(action == "clear" ? nil : action) { shown, error in
            precondition(error == nil && shown == (action == "good"))
            done.resume()
          }
        }
      }
      _ = await stopped.next()
      precondition(cancelled == (action == "close" ? 2 : 1))
    }
  }
}
