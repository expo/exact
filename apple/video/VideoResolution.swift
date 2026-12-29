import AVFoundation

/// The player learns the aspect ratio after it has already requested a variant.
/// Use the box until then. AVFoundation applies this preference only to HLS,
/// including playlists served at addresses without a file extension.
func videoResolution(box: CGSize, scale: CGFloat, fit: UInt32, picture: CGSize) -> CGSize {
  guard box.width > 0, box.height > 0, scale > 0 else { return .zero }
  var size = box
  if fit != 1, picture.width > 0, picture.height > 0, picture.width.isFinite,
    picture.height.isFinite
  {
    let x = box.width / picture.width
    let y = box.height / picture.height
    let ratio: CGFloat
    switch fit {
    case 3: ratio = max(x, y)
    case 4: ratio = 1
    case 5: ratio = min(1, x, y)
    default: ratio = min(x, y)
    }
    size = CGSize(width: picture.width * ratio, height: picture.height * ratio)
  }
  return CGSize(width: ceil(size.width * scale), height: ceil(size.height * scale))
}

extension AVPlayerItem {
  @MainActor func fitVideo(
    to box: CGSize, scale: CGFloat, fit: UInt32, picture: CGSize, looper: AVPlayerLooper?
  ) {
    guard let asset = asset as? AVURLAsset, !asset.url.isFileURL else { return }
    let limit = videoResolution(box: box, scale: scale, fit: fit, picture: picture)
    if limit != .zero && preferredMaximumResolution != limit {
      preferredMaximumResolution = limit
      // A looper has already prepared the next pass at the old size.
      for copy in looper?.loopingPlayerItems ?? [] where copy !== self {
        copy.preferredMaximumResolution = limit
      }
    }
  }
}
