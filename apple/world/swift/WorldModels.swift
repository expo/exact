import Foundation

/// One per canvas. Close before releasing the canvas handle.
@MainActor final class WorldModels {
  typealias Answer = (Bool, String?) -> Void
  private let configuration: URLSessionConfiguration
  private let submissions = DispatchQueue(label: "Exact.WorldModels")
  private var active: [String: ModelDownload] = [:]
  private var closed = false

  init(configuration: URLSessionConfiguration = .ephemeral) {
    let configuration = configuration.copy() as! URLSessionConfiguration
    self.configuration = configuration
    configuration.timeoutIntervalForResource = 30
    configuration.urlCache = nil
    configuration.httpCookieStorage = nil
    configuration.urlCredentialStorage = nil
  }

  func send(_ canvas: OpaquePointer, place: String, url: URL?, answer: @escaping Answer) {
    guard !closed else { return answer(false, "The canvas is closed.") }
    if let url, url.scheme?.lowercased() != "https" || url.host == nil {
      return answer(false, "Use an HTTPS address for the model.")
    }
    guard active[place] != nil || active.count < 2 else {
      return answer(false, "Wait for a model request to finish before starting another place.")
    }
    let handle = Array(place.utf8).withUnsafeBufferPointer {
      exact_world_model_begin(canvas, $0.baseAddress, $0.count, 96 << 20)
    }
    guard let handle else { return answer(false, "The world is not ready for models.") }
    let request = ModelDownload(handle: handle, queue: submissions, answer: answer)
    let previous = active.updateValue(request, forKey: place)
    request.complete = { [weak self, weak request] shown, error in
      guard let self, let request, self.active[place] === request else { return }
      self.active[place] = nil
      answer(shown, error)
    }
    request.start(url, configuration: configuration)
    previous?.cancel("Another request replaced this model.")
  }

  func close() {
    closed = true
    let pending = active
    active.removeAll()
    for request in pending.values { request.cancel("The canvas closed.") }
  }
}

/// The worker owns the handle after the last chunk. A queued submission
/// that is cancelled before it runs releases the handle here instead.
private final class ModelStream: @unchecked Sendable {
  var handle: OpaquePointer?
  init(_ handle: OpaquePointer) { self.handle = handle }
  deinit {
    if let handle { exact_world_model_cancel(handle) }
  }

  func finish(_ load: Bool) -> (Bool, String?) {
    var result: (Bool, String?) = (false, nil)
    withUnsafeMutablePointer(to: &result) { pointer in
      exact_world_model_finish(handle!, load, UInt(bitPattern: pointer)) {
        context, shown, bytes, count in
        let error = bytes.map {
          String(decoding: UnsafeBufferPointer(start: $0, count: count), as: UTF8.self)
        }
        UnsafeMutablePointer<(Bool, String?)>(bitPattern: context)!.pointee = (shown, error)
      }
    }
    handle = nil
    return result
  }
}

@MainActor private final class ModelDownload: NSObject, @preconcurrency URLSessionDataDelegate {
  let answer: WorldModels.Answer
  var complete: WorldModels.Answer?
  private var stream: ModelStream?
  private var task: URLSessionDataTask?
  private let queue: DispatchQueue

  init(handle: OpaquePointer, queue: DispatchQueue, answer: @escaping WorldModels.Answer) {
    stream = ModelStream(handle)
    self.queue = queue
    self.answer = answer
  }

  func start(_ url: URL?, configuration: URLSessionConfiguration) {
    guard let url else { return submit(false) }
    let session = URLSession(configuration: configuration, delegate: self, delegateQueue: .main)
    task = session.dataTask(with: url)
    task?.resume()
    session.finishTasksAndInvalidate()
  }

  func cancel(_ reason: String) {
    complete = nil
    task?.cancel()
    stream = nil
    answer(false, reason)
  }

  private func submit(_ load: Bool) {
    // A replacement releases queued bytes immediately. Once finish starts,
    // later submissions wait for its frame, even if its answer is obsolete.
    queue.async { [weak self, weak stream] in
      guard let stream else { return }
      let (shown, error) = stream.finish(load)
      DispatchQueue.main.async { [weak self] in self?.complete?(shown, error) }
    }
  }

  func urlSession(
    _ session: URLSession, task: URLSessionTask,
    willPerformHTTPRedirection response: HTTPURLResponse, newRequest request: URLRequest,
    completionHandler: @escaping (URLRequest?) -> Void
  ) {
    completionHandler(nil)
  }

  func urlSession(
    _ session: URLSession, dataTask: URLSessionDataTask, didReceive response: URLResponse,
    completionHandler: @escaping (URLSession.ResponseDisposition) -> Void
  ) {
    guard let http = response as? HTTPURLResponse, http.statusCode == 200 else {
      completionHandler(.cancel)
      complete?(
        false,
        "The server did not return a model (HTTP \((response as? HTTPURLResponse)?.statusCode ?? 0))."
      )
      complete = nil
      return
    }
    completionHandler(.allow)
  }

  func urlSession(_ session: URLSession, dataTask: URLSessionDataTask, didReceive data: Data) {
    guard let handle = stream?.handle else { return }
    let accepted = data.withUnsafeBytes {
      exact_world_model_append(handle, $0.bindMemory(to: UInt8.self).baseAddress, $0.count)
    }
    if !accepted {
      task?.cancel()
      complete?(false, "The model exceeds 96 MiB.")
      complete = nil
    }
  }

  func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
    self.task = nil
    guard complete != nil else { return }
    if let error { complete?(false, error.localizedDescription) } else { submit(true) }
  }
}
