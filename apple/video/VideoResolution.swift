import AVFoundation

/// The player learns the aspect ratio after it has already requested a variant.
/// Use the box until then. AVFoundation applies this preference only to HLS,
/// including playlists served at addresses without a file extension.
func videoResolution(box: CGSize, scale: CGFloat, fit: UInt32, picture: CGSize) -> CGSize {
  guard box.width > 0, box.height > 0, scale > 0, box.width.isFinite, box.height.isFinite,
    scale.isFinite
  else { return .zero }
  var size = box
  if fit != 1, picture.width > 0, picture.height > 0, picture.width.isFinite,
    picture.height.isFinite
  {
    let x = box.width / picture.width
    let y = box.height / picture.height
    let ratio: CGFloat
    switch fit {
    case 3: ratio = max(x, y)
    // The current rendition gives only the aspect ratio for adaptive video.
    // Leave room for a sharper rendition even with none or scale-down.
    case 4: ratio = max(1, min(x, y))
    default: ratio = min(x, y)
    }
    size = CGSize(width: picture.width * ratio, height: picture.height * ratio)
  }
  return CGSize(width: ceil(size.width * scale), height: ceil(size.height * scale))
}

/// The applier configures a video before it mounts or resizes the view.
struct VideoResolution {
  var snapshot: (size: CGSize, scale: CGFloat)? {
    didSet {
      // Playlist preparation can finish before the view has mounted but after configure returns.
      if let snapshot, snapshot.size.width > 0, snapshot.size.height > 0, snapshot.scale > 0 {
        viewport = snapshot
      } else {
        snapshot = nil
      }
    }
  }
  private var viewport: (size: CGSize, scale: CGFloat)?
  var template: AVPlayerItem?

  @MainActor mutating func update(
    _ item: AVPlayerItem, box: CGSize, scale: CGFloat, fit: UInt32, picture: CGSize,
    inline: Bool, looper: AVPlayerLooper?
  ) {
    guard let asset = item.asset as? AVURLAsset, !asset.url.isFileURL else { return }
    if snapshot == nil, box.width > 0, box.height > 0, scale > 0 {
      viewport = (box, scale)
    }
    let limit =
      inline
      ? videoResolution(
        box: viewport?.size ?? .zero, scale: viewport?.scale ?? scale, fit: fit, picture: picture
      ) : .zero
    func apply(_ target: AVPlayerItem) {
      if target.preferredMaximumResolution != limit { target.preferredMaximumResolution = limit }
    }
    apply(item)
    if let template { apply(template) }
    for copy in looper?.loopingPlayerItems ?? [] where copy !== item { apply(copy) }
  }
}

@MainActor func startVideo<View>(_: View, _: URL, _: UInt32) -> AVQueuePlayer? { nil }

func preparingVideo<T>(_: T) -> Bool { false }
func cancelVideoStart<T>(_: T) {}
