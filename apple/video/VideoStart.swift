import AVFoundation

/// Only the master travels through the loader. The original media playlists and
/// segments stay on HTTP so AVPlayer can measure throughput and switch down.
private final class VideoStartQueue: AVQueuePlayer, AVAssetResourceLoaderDelegate {
  var master = Data()
  var preparation: Task<Void, Never>?
  var route: NSKeyValueObservation?

  deinit { preparation?.cancel() }

  func resourceLoader(
    _ loader: AVAssetResourceLoader,
    shouldWaitForLoadingOfRequestedResource request: AVAssetResourceLoadingRequest
  ) -> Bool {
    guard let data = request.dataRequest else { return false }
    data.respond(with: master)
    request.finishLoading()
    return true
  }
}

@MainActor func startVideo(_ view: SceneVideoView, _ url: URL, _ flags: UInt32) -> AVQueuePlayer? {
  guard flags & (1 << 11) != 0, url.pathExtension.lowercased() == "m3u8",
    ["http", "https"].contains(url.scheme?.lowercased())
  else { return nil }
  let queue = VideoStartQueue()
  queue.preparation = Task { [weak view, weak queue] in
    let master = try? await videoMaster(url)
    guard let view, let queue, view.player === queue, queue.currentItem == nil else { return }
    guard let master, !queue.isExternalPlaybackActive,
      let address = URL(string: "exact-\(url.absoluteString)")
    else {
      view.finishVideoStart(queue, AVPlayerItem(url: url))
      return
    }
    queue.master = master
    let asset = AVURLAsset(url: address)
    asset.resourceLoader.setDelegate(queue, queue: .main)
    let item = AVPlayerItem(asset: asset)
    item.startsOnFirstEligibleVariant = true
    queue.route = queue.observe(\.isExternalPlaybackActive, options: [.new]) {
      [weak view] player, _ in
      DispatchQueue.main.async {
        guard let view, view.player === player, player.isExternalPlaybackActive else { return }
        player.route = nil
        view.resumeOrdinaryVideo()
      }
    }
    view.finishVideoStart(queue, item)
  }
  return queue
}

func videoStartRequest(_ url: URL) -> URLRequest {
  var request = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 3)
  request.allowsExpensiveNetworkAccess = false
  request.allowsConstrainedNetworkAccess = false
  return request
}

private func playlist(_ url: URL) async throws -> [String] {
  let (bytes, response) = try await URLSession.shared.bytes(for: videoStartRequest(url))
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
private func videoMaster(_ url: URL) async throws -> Data? {
  let lines = try await playlist(url)
  guard lines.first == "#EXTM3U" else { return nil }
  var header = ["#EXTM3U"]
  var variants: [(pixels: Int, tag: String, url: URL)] = []
  var iterator = lines.dropFirst().makeIterator()
  while let tag = iterator.next() {
    if tag.hasPrefix("#EXT-X-VERSION:") || tag == "#EXT-X-INDEPENDENT-SEGMENTS" {
      header.append(tag)
      continue
    }
    guard tag.hasPrefix("#EXT-X-STREAM-INF:"), !tag.contains("AUDIO="),
      !tag.contains("VIDEO="), !tag.contains("SUBTITLES="),
      let field = tag.dropFirst("#EXT-X-STREAM-INF:".count).split(separator: ",")
        .first(where: { $0.hasPrefix("RESOLUTION=") }),
      let size = field.split(separator: "=").last,
      let split = size.firstIndex(of: "x"),
      let width = UInt16(size[..<split]), width > 0,
      let height = UInt16(size[size.index(after: split)...]), height > 0,
      let path = iterator.next(), !path.hasPrefix("#"), !path.contains("{$"),
      let child = URL(string: path, relativeTo: url)?.absoluteURL,
      child.scheme == url.scheme, child.host == url.host, child.port == url.port,
      variants.count < 8
    else { return nil }
    variants.append((Int(width) * Int(height), tag, child))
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
    for try await safe in group where !safe { return false }
    return true
  }
  guard clear else { return nil }
  // The item's preferredMaximumResolution determines eligibility, including
  // when every variant is larger than the box.
  for variant in variants.sorted(by: { $0.pixels > $1.pixels }) {
    header += [variant.tag, variant.url.absoluteString]
  }
  return Data((header.joined(separator: "\n") + "\n").utf8)
}
