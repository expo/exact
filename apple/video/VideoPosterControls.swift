import AVKit

#if os(iOS)
  private typealias Transport = AVPlayerViewController
#else
  private typealias Transport = AVPlayerView
#endif

extension Transport: PosterTransport {
  func watchDisplay(_ changed: @escaping @MainActor () -> Void) -> NSKeyValueObservation {
    observe(\.isReadyForDisplay) { _, _ in DispatchQueue.main.async { changed() } }
  }
}
