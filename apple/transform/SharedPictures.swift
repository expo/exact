#if os(macOS)
  import AppKit
#else
  import UIKit
#endif

extension CGSize {
  var isPictureSize: Bool { width > 0 && height > 0 && width.isFinite && height.isFinite }
}

private struct PhotoPixels {
  let image: CGImage
  let size, natural: CGSize
  var valid: Bool { size.isPictureSize && natural.isPictureSize }
}

extension SceneImageView: SharedPictureView {
  fileprivate var raster: PhotoPixels? {
    #if os(macOS)
      guard let image = currentImage else { return nil }
      return PhotoPixels(image: image, size: natural, natural: natural)
    #else
      guard let shown = displayedImage, let image = shown.cgImage else { return nil }
      return PhotoPixels(image: image, size: shown.size, natural: natural)
    #endif
  }
}

/// Keep the shares of each fit on reversal. Both fits use the box of the
/// current frame, including when its aspect ratio crosses that of the photo.
private struct PicturePose {
  var box: CGRect
  var opacity: Float
  var x, y: SIMD4<Float>
  var fits = SIMD8<Double>.zero

  @MainActor init(_ host: SessionView, _ scene: Snapshot, _ place: SharedPlace) {
    let view = place.view
    box = view.convert(view.bounds, to: host)
    opacity = place.pictureOpacity
    let p: ExactScenePaint = scene.row(place.id, .paint) ?? .init()
    x = SIMD4(p.top_left_x, p.top_right_x, p.bottom_right_x, p.bottom_left_x)
    y = SIMD4(p.top_left_y, p.top_right_y, p.bottom_right_y, p.bottom_left_y)
    let style: ExactSceneImageStyle? = scene.row(place.id, .imagestyle)
    fits[Int(style?.fit ?? 0)] = 1
  }

  func toward(_ end: Self, _ fraction: CGFloat) -> Self {
    var pose = self
    func mix(_ a: CGFloat, _ b: CGFloat) -> CGFloat { a + (b - a) * fraction }
    pose.box = CGRect(
      x: mix(box.minX, end.box.minX), y: mix(box.minY, end.box.minY),
      width: mix(box.width, end.box.width), height: mix(box.height, end.box.height))
    let f = Float(fraction)
    pose.opacity += (end.opacity - opacity) * f
    pose.x += (end.x - x) * f
    pose.y += (end.y - y) * f
    pose.fits += (end.fits - fits) * Double(fraction)
    return pose
  }

  func fitted(_ pixels: PhotoPixels) -> CGRect {
    let size = pixels.size
    let (w, h) = (box.width, box.height)
    let across = w / size.width
    let down = h / size.height
    let contained = min(across, down)
    // A decode for none may keep only the center crop. Like the view, use the
    // full size to choose between centering that crop and fitting its pixels.
    let centered = pixels.natural.width <= w && pixels.natural.height <= h
    let factor =
      fits[2] * contained + fits[3] * max(across, down)
      + fits[4] + fits[5] * (centered ? 1 : contained)
    let fill = fits[0] + fits[1]
    let width = size.width * factor + w * fill
    let height = size.height * factor + h * fill
    return CGRect(x: (w - width) / 2, y: (h - height) / 2, width: width, height: height)
  }

  @MainActor func clip(_ layer: CALayer) {
    if x.min() == x.max(), x == y {
      layer.mask = nil
      layer.cornerRadius = min(CGFloat(x[0]), min(box.width, box.height) / 2)
      return
    }
    layer.cornerRadius = 0
    let shape = layer.mask as? CAShapeLayer ?? CAShapeLayer()
    shape.frame = layer.bounds
    shape.contentsScale = layer.contentsScale
    #if os(macOS)
      shape.path = MacBoxBorder(x: x, y: y).path(in: layer.bounds)
    #else
      let radii = (0..<4).map { (CGFloat(x[$0]), CGFloat(y[$0])) }
      shape.path = roundedBoxPath(0, 0, box.width, box.height, radii)
    #endif
    layer.mask = shape
  }
}

@MainActor func capturePicture(_ host: SessionView, _ scene: Snapshot, _ place: SharedPlace)
  -> PictureMove?
{
  guard let image = place.view as? SceneImageView else { return nil }
  let moving = PictureFlight.on(place.layer)
  let start = moving?.movingPose ?? PicturePose(host, scene, place)
  let pixels = moving?.pixels ?? image.raster
  guard start.box.size.isPictureSize, pixels?.valid != false else { return nil }
  return { next, timing in
    guard let target = next.view as? SceneImageView, let root = host.layer as CALayer? else {
      return
    }
    let end = PicturePose(host, scene, next)
    guard end.box.size.isPictureSize, target.raster?.valid != false else { return }
    let oldArea = start.box.width * start.box.height
    let newArea = end.box.width * end.box.height
    let now = root.convertTime(CACurrentMediaTime(), from: nil)
    if (oldArea <= newArea && place.cut) || (newArea <= oldArea && next.cut) {
      let fade = timing.animation("opacity", from: 0, to: next.layer.opacity, now: now)
      if timing.duration == 0 { fade.beginTime = now }
      next.layer.add(fade, forKey: "exact.picture.fade")
    } else if let pixels {
      let flight = PictureFlight(start, end, pixels, target, timing, now)
      flight.start(host, root, next.layer)
    }
  }
}

@MainActor func stopPicture(_ layer: CALayer) {
  layer.removeAnimation(forKey: "exact.picture.fade")
  PictureFlight.on(layer)?.stop()
}

@MainActor func updateBorrowedPicture(_ view: SceneImageView) {
  guard let layer = view.layer as CALayer? else { return }
  PictureFlight.on(layer)?.updateBorrowedPixels()
}

/// Only the layer travels. The mounted image keeps its final hit region,
/// accessibility element and decode request from the first frame.
@MainActor final class PictureFlight: NSObject {
  private static let key = unsafeBitCast(PictureFlight.self, to: UnsafeRawPointer.self)
  private weak var target: SceneImageView?
  private weak var slot: CALayer?
  private let box = CALayer()
  private let picture = CALayer()
  private let from, to: PicturePose
  private let clock: CABasicAnimation
  private var link: CADisplayLink?
  private final class Frames: NSObject {
    weak var flight: PictureFlight?
    @MainActor @objc func tick() { flight?.step() }
  }
  deinit { link?.invalidate() }

  private var shown: PicturePose
  fileprivate var movingPose: PicturePose? { link == nil ? nil : shown }
  fileprivate var pixels: PhotoPixels

  static func on(_ layer: CALayer) -> PictureFlight? {
    objc_getAssociatedObject(layer, key) as? PictureFlight
  }

  fileprivate init(
    _ from: PicturePose, _ to: PicturePose, _ pixels: PhotoPixels,
    _ target: SceneImageView, _ timing: ExactSceneTransitionTiming, _ now: Double
  ) {
    (self.from, self.to, self.shown) = (from, to, from)
    (self.pixels, self.target) = (pixels, target)
    clock = timing.animation("opacity", from: 0, to: 1, now: now)
    if timing.duration == 0 { clock.beginTime = now }
  }

  func start(_ host: SessionView, _ root: CALayer, _ slot: CALayer) {
    self.slot = slot
    objc_setAssociatedObject(slot, Self.key, self, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    let hide = CABasicAnimation(keyPath: "opacity")
    hide.fromValue = 0
    hide.toValue = 0
    hide.duration = .infinity
    slot.add(hide, forKey: "exact.picture")
    box.contentsScale = root.contentsScale
    box.masksToBounds = true
    // Page ranks use UInt32. Pinned headers sit one rank above them.
    box.zPosition = CGFloat(1 << 33)
    box.addSublayer(picture)
    root.addSublayer(box)
    let frames = Frames()
    frames.flight = self
    #if os(macOS)
      let display = host.displayLink(target: frames, selector: #selector(Frames.tick))
    #else
      let display = CADisplayLink(target: frames, selector: #selector(Frames.tick))
    #endif
    link = display
    display.add(to: .main, forMode: .common)
    step()
  }

  func stop() {
    link?.invalidate()
    box.removeFromSuperlayer()
    guard let slot, Self.on(slot) === self else { return }
    slot.removeAnimation(forKey: "exact.picture")
    objc_setAssociatedObject(slot, Self.key, nil, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  }

  // Keep the thumbnail inside the arriving view until its own request finishes.
  // The decoder alone owns the view's image, intrinsic size and load events.
  func updateBorrowedPixels() {
    guard link == nil else { return }
    guard let slot, let target, target.waitsForPicture else { return stop() }
    CATransaction.begin()
    CATransaction.setDisableActions(true)
    if box.superlayer !== slot {
      slot.removeAnimation(forKey: "exact.picture")
      box.opacity = 1
      box.zPosition = 0
      box.mask = nil
      box.cornerRadius = 0
      slot.addSublayer(box)
    }
    var landed = to
    landed.box = slot.bounds
    box.frame = slot.bounds
    picture.frame = landed.fitted(pixels)
    CATransaction.commit()
  }

  func step() {
    guard let root = box.superlayer, let target, target.window != nil else { return stop() }
    let now = root.convertTime(CACurrentMediaTime(), from: nil)
    if now >= clock.beginTime + clock.duration {
      guard target.raster == nil else { return stop() }
      link?.invalidate()
      link = nil
      return updateBorrowedPixels()
    }
    let progress = clock.toValue as? Int == 0 ? 0 : clock.motionProgress(at: now)
    shown = from.toward(to, progress)
    if let decoded = target.raster {
      guard decoded.valid else { return stop() }
      pixels = decoded
    }
    CATransaction.begin()
    CATransaction.setDisableActions(true)
    box.frame = shown.box
    box.opacity = shown.opacity
    shown.clip(box)
    if picture.contents as AnyObject? !== pixels.image { picture.contents = pixels.image }
    picture.frame = shown.fitted(pixels)
    CATransaction.commit()
  }
}
