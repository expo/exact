import AVFoundation

/// The host and its video views share a short window of measured transfers.
/// Keep the window across player replacement and list row recycling.
@MainActor final class VideoRates {
  private static let key = unsafeBitCast(VideoRates.self, to: UnsafeRawPointer.self)
  private var samples: [(time: TimeInterval, rate: Double)] = []

  static func of(_ owner: NSObject) -> VideoRates? {
    objc_getAssociatedObject(owner, key) as? VideoRates
  }

  static func attach(_ view: SceneVideoView, to host: SessionView) {
    let rates = of(host) ?? VideoRates()
    if of(view) === rates { return }
    objc_setAssociatedObject(host, key, rates, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    objc_setAssociatedObject(view, key, rates, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  }

  func record(_ rate: Double, at time: TimeInterval) {
    guard rate.isFinite, rate > 0 else { return }
    samples.append((time, rate))
    samples.sort { $0.time < $1.time }
    if samples.count > 4 { samples.removeFirst() }
  }

  func budget(at time: TimeInterval) -> Double? {
    samples.filter { time - $0.time < 30 }.map(\.rate).max().map { $0 * 0.85 }
  }

  func sample(_ item: AVPlayerItem) {
    // Reading the access log synchronously contacts the media server.
    let time = ProcessInfo.processInfo.systemUptime
    DispatchQueue.global(qos: .utility).async { [weak self] in
      guard let rate = item.accessLog()?.events.last?.observedBitrate else { return }
      DispatchQueue.main.async { [weak self] in self?.record(rate, at: time) }
    }
  }
}

@MainActor func shareVideoRates(_ view: SceneVideoView, _ host: SessionView) {
  VideoRates.attach(view, to: host)
}

/// Only the master travels through the loader. The original media playlists and
/// segments stay on HTTP so AVPlayer can measure throughput and switch down.
private final class VideoStartQueue: AVQueuePlayer, AVAssetResourceLoaderDelegate {
  var address: URL?
  var master = Data()
  var preparation: Task<Void, Never>?
  private var firstItem: NSKeyValueObservation?
  private var logEntry: NSObjectProtocol?
  var route: NSKeyValueObservation?

  deinit {
    preparation?.cancel()
    stopMeasuring()
  }

  func stopMeasuring() {
    firstItem = nil
    if let logEntry { NotificationCenter.default.removeObserver(logEntry) }
    logEntry = nil
  }

  // A looper can enqueue its first replica after installation returns.
  @MainActor func measureFirstItem(_ rates: VideoRates) {
    firstItem = observe(\.currentItem, options: [.new]) { [weak self] _, change in
      let item = change.newValue ?? nil
      DispatchQueue.main.async {
        guard let self, self.firstItem != nil else { return }
        guard self.logEntry == nil, let item, self.currentItem === item,
          item.startsOnFirstEligibleVariant
        else {
          self.stopMeasuring()
          return
        }
        self.measure(item, rates)
      }
    }
  }

  @MainActor private func measure(_ item: AVPlayerItem, _ rates: VideoRates) {
    logEntry = NotificationCenter.default.addObserver(
      forName: .AVPlayerItemNewAccessLogEntry, object: item, queue: nil
    ) { [weak self, weak item] _ in
      DispatchQueue.main.async {
        guard let self, self.logEntry != nil, let item else { return }
        rates.sample(item)
      }
    }
  }

  func resourceLoader(
    _ loader: AVAssetResourceLoader,
    shouldWaitForLoadingOfRequestedResource request: AVAssetResourceLoadingRequest
  ) -> Bool {
    guard let address, request.request.url == address else { return false }
    if let info = request.contentInformationRequest {
      info.contentType = "com.apple.mpegurl"
      info.contentLength = Int64(master.count)
      info.isByteRangeAccessSupported = true
    }
    if let data = request.dataRequest {
      guard
        let bytes = videoMasterRange(
          master, offset: data.requestedOffset, length: data.requestedLength,
          toEnd: data.requestsAllDataToEndOfResource)
      else {
        request.finishLoading(with: URLError(.badServerResponse))
        return true
      }
      data.respond(with: bytes)
    }
    request.finishLoading()
    return true
  }
}

func videoMasterRange(_ master: Data, offset: Int64, length: Int, toEnd: Bool) -> Data? {
  guard offset >= 0, offset <= master.count, length >= 0 else { return nil }
  let remaining = master.dropFirst(Int(offset))
  return toEnd ? remaining : remaining.prefix(length)
}

func preparingVideo(_ player: AVQueuePlayer?) -> Bool {
  (player as? VideoStartQueue)?.preparation != nil
}

func cancelVideoStart(_ player: AVQueuePlayer?) {
  guard let queue = player as? VideoStartQueue else { return }
  queue.preparation?.cancel()
  queue.preparation = nil
  queue.stopMeasuring()
  queue.route = nil
}

@MainActor func startVideo(_ view: SceneVideoView, _ url: URL, _ flags: UInt32) -> AVQueuePlayer? {
  guard flags & (1 << 11) != 0, url.pathExtension.lowercased() == "m3u8",
    ["http", "https"].contains(url.scheme?.lowercased())
  else { return nil }
  let queue = VideoStartQueue()
  let rates = VideoRates.of(view)
  queue.preparation = Task { [weak view, weak queue] in
    guard !Task.isCancelled else { return }
    let master = try? await videoMaster(
      url, budget: rates?.budget(at: ProcessInfo.processInfo.systemUptime))
    guard !Task.isCancelled, let view, let queue, view.player === queue else { return }
    queue.preparation = nil
    // Both hosts keep the latest seek until the first item (or loop replica)
    // is ready. Apply the clip boundary as soon as the item joins the queue.
    @MainActor func install(_ item: AVPlayerItem) {
      view.finishVideoStart(queue, item)
      followVideoPart(view)
    }
    guard let master, !queue.isExternalPlaybackActive,
      let address = URL(string: "exact-\(url.absoluteString)")
    else {
      install(AVPlayerItem(url: url))
      return
    }
    queue.address = address
    queue.master = master
    let asset = AVURLAsset(url: address)
    asset.resourceLoader.setDelegate(queue, queue: .main)
    let item = AVPlayerItem(asset: asset)
    item.startsOnFirstEligibleVariant = true
    queue.route = queue.observe(\.isExternalPlaybackActive, options: [.new]) {
      [weak view] player, _ in
      DispatchQueue.main.async {
        guard let view, view.player === player, player.route != nil, player.isExternalPlaybackActive
        else { return }
        player.route = nil
        view.resumeOrdinaryVideo()
      }
    }
    if let rates { queue.measureFirstItem(rates) }
    install(item)
  }
  return queue
}

@MainActor private func followVideoPart<T>(_: T) {}

func videoStartRequest(_ url: URL) -> URLRequest {
  var request = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 3)
  request.allowsExpensiveNetworkAccess = false
  request.allowsConstrainedNetworkAccess = false
  return request
}

private final class NoPlaylistRedirect: NSObject, URLSessionTaskDelegate {
  func urlSession(
    _ session: URLSession, task: URLSessionTask,
    willPerformHTTPRedirection response: HTTPURLResponse,
    newRequest request: URLRequest, completionHandler: @escaping (URLRequest?) -> Void
  ) {
    completionHandler(nil)
  }
}

private func playlist(_ url: URL) async throws -> [String] {
  let (bytes, response) = try await URLSession.shared.bytes(
    for: videoStartRequest(url), delegate: NoPlaylistRedirect())
  guard response.url == url, (response as? HTTPURLResponse)?.statusCode == 200 else {
    throw URLError(.badServerResponse)
  }
  var data = Data()
  for try await byte in bytes {
    guard data.count < 128 * 1024 else { throw URLError(.dataLengthExceedsMaximum) }
    data.append(byte)
  }
  guard let text = String(data: data, encoding: .utf8) else {
    throw URLError(.cannotDecodeContentData)
  }
  return text.split(whereSeparator: \.isNewline).map(String.init)
}

/// Keep unfamiliar master tags, rendition groups, live streams and key handling
/// entirely with AVPlayer. A key can appear only in a child playlist.
func videoMaster(_ url: URL, budget: Double? = nil) async throws -> Data? {
  let lines = try await playlist(url)
  guard lines.first == "#EXTM3U" else { return nil }
  var header = ["#EXTM3U"]
  var variants: [(pixels: Int, rate: Double, tag: String, url: URL)] = []
  var iterator = lines.dropFirst().makeIterator()
  while let tag = iterator.next() {
    if tag.hasPrefix("#EXT-X-VERSION:") || tag == "#EXT-X-INDEPENDENT-SEGMENTS" {
      header.append(tag)
      continue
    }
    var quoted = false
    let attributes = tag.dropFirst("#EXT-X-STREAM-INF:".count).split { character in
      if character == "\"" { quoted.toggle() }
      return character == "," && !quoted
    }.map { $0.trimmingCharacters(in: .whitespaces) }
    guard tag.hasPrefix("#EXT-X-STREAM-INF:"), !tag.contains("AUDIO="),
      !tag.contains("VIDEO="), !tag.contains("SUBTITLES="),
      let field = attributes.first(where: { $0.hasPrefix("RESOLUTION=") }),
      let size = field.split(separator: "=").last,
      let split = size.firstIndex(of: "x"),
      let width = UInt16(size[..<split]), width > 0,
      let height = UInt16(size[size.index(after: split)...]), height > 0,
      let path = iterator.next(), !path.hasPrefix("#"), !path.contains("{$"),
      let child = URL(string: path, relativeTo: url)?.absoluteURL,
      child.scheme == url.scheme, child.host == url.host, child.port == url.port,
      variants.count < 8
    else { return nil }
    func rate(_ name: String) -> Double? {
      guard let field = attributes.first(where: { $0.hasPrefix(name) }),
        let value = UInt64(field.dropFirst(name.count)), value > 0
      else { return nil }
      return Double(value)
    }
    guard let bandwidth = rate("AVERAGE-BANDWIDTH=") ?? rate("BANDWIDTH=") else { return nil }
    variants.append((Int(width) * Int(height), bandwidth, tag, child))
  }
  guard variants.count > 1 else { return nil }
  let clear = try await withThrowingTaskGroup(of: Bool.self) { group in
    for variant in variants {
      group.addTask {
        let media = try await playlist(variant.url)
        return media.first == "#EXTM3U" && media.contains("#EXT-X-ENDLIST")
          && !media.contains(where: { $0.hasPrefix("#EXT-X-KEY") })
      }
    }
    for try await safe in group where !safe {
      group.cancelAll()
      return false
    }
    return true
  }
  guard clear else { return nil }
  // The item's preferredMaximumResolution determines eligibility, including
  // when every variant is larger than the box.
  let ordered = variants.sorted { a, b in
    if let budget {
      if (a.rate <= budget) != (b.rate <= budget) { return a.rate <= budget }
      if a.rate > budget && a.rate != b.rate { return a.rate < b.rate }
    }
    return a.pixels > b.pixels
  }
  for variant in ordered {
    header += [variant.tag, variant.url.absoluteString]
  }
  return Data((header.joined(separator: "\n") + "\n").utf8)
}
