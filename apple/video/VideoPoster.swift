import AVFoundation

#if os(iOS)
  import UIKit
  typealias PosterParent = UIView
  typealias PosterLoader = ImageLoader
#else
  import AppKit
  typealias PosterParent = NSView
  typealias PosterLoader = MacImageLoader
#endif

@MainActor protocol PosterTransport: AnyObject {
  var contentOverlayView: PosterParent? { get }
  var isReadyForDisplay: Bool { get }
  func watchDisplay(_ changed: @escaping @MainActor () -> Void) -> NSKeyValueObservation
}

/// Play and a visible frame can arrive in either order. Keep the decision to show the
/// film for this source even when a later update replaces the poster or pauses the player.
@MainActor private final class VideoPoster {
  static let key = unsafeBitCast(VideoPoster.self, to: UnsafeRawPointer.self)
  weak var view: SceneVideoView?
  var picture: SceneImageView?
  var source = ""
  var loaded = false
  var started = false
  var finished = false
  var rate: NSKeyValueObservation?
  var jump: NSObjectProtocol?
  var ready: NSKeyValueObservation?
  weak var output: AnyObject?

  init(_ view: SceneVideoView) {
    self.view = view
    started = (view.player?.rate ?? 0) != 0 || (view.resumeAt?.seconds ?? 0) > 0
    if let item = view.player?.currentItem {
      jump = NotificationCenter.default.addObserver(
        forName: AVPlayerItem.timeJumpedNotification, object: item, queue: .main
      ) { [weak self] _ in
        MainActor.assumeIsolated {
          guard let self, (self.view?.player?.currentTime().seconds ?? 0) > 0 else { return }
          self.start()
        }
      }
    }
    rate = view.player?.observe(\.rate, options: [.new]) { [weak self] _, change in
      guard let rate = change.newValue, rate != 0 else { return }
      DispatchQueue.main.async { self?.start() }
    }
  }

  deinit {
    if let jump { NotificationCenter.default.removeObserver(jump) }
  }

  func start() {
    started = true
    place()
  }

  func clear() {
    guard let picture else { return }
    #if os(iOS)
      picture.cancelImage()
    #else
      picture.resetForRecycle(newId: 0)
    #endif
    picture.removeFromSuperview()
    self.picture = nil
    loaded = false
    view?.playerLayer.isHidden = false
    #if os(macOS)
      view?.snapshotStillLayer.isHidden = false
    #endif
  }

  func place() {
    guard let view, !finished else { return }
    let face = view.controls as? PosterTransport
    let layer = view.playerLayer
    let transport = layer.player == nil ? face : nil
    let target: AnyObject = (transport as AnyObject?) ?? layer
    if output !== target {
      output = target
      if let transport {
        ready = transport.watchDisplay { [weak self] in self?.place() }
      } else {
        ready = layer.observe(\.isReadyForDisplay) { [weak self] _, _ in
          DispatchQueue.main.async { self?.place() }
        }
      }
    }
    if started && (transport?.isReadyForDisplay ?? layer.isReadyForDisplay) {
      finished = true
      ready = nil
      rate = nil
      if let jump { NotificationCenter.default.removeObserver(jump) }
      jump = nil
      clear()
      return
    }
    guard let picture else { return }
    let parent = face?.contentOverlayView ?? view
    if picture.superview !== parent { parent.addSubview(picture) }
    if picture.frame != parent.bounds { picture.frame = parent.bounds }
    // AVKit draws its own picture behind the overlay. Mask it even in the margins
    // of a contained poster. A plain player leaves the authored background visible.
    layer.isHidden = loaded
    #if os(iOS)
      picture.backgroundColor = loaded && transport != nil ? .black : .clear
    #else
      view.snapshotStillLayer.isHidden = loaded
      picture.layer?.backgroundColor = loaded && transport != nil ? .black : nil
    #endif
  }
}

extension SceneVideoView {
  fileprivate var poster: VideoPoster? {
    get { objc_getAssociatedObject(self, VideoPoster.key) as? VideoPoster }
    set {
      objc_setAssociatedObject(self, VideoPoster.key, newValue, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    }
  }

  func showPoster(_ source: String, kind: UInt32, fit: UInt32, loader: PosterLoader) {
    guard !source.isEmpty || poster != nil else { return }
    let fit: UInt32 = fit == 0 ? 2 : fit
    let state = poster ?? VideoPoster(self)
    if poster == nil { poster = state }
    if !state.source.utf8.elementsEqual(source.utf8) {
      state.clear()
      state.source = source
    }
    guard !state.finished, !source.isEmpty else { return }
    #if os(iOS)
      let image = state.picture ?? SceneImageView(frame: bounds)
      image.isUserInteractionEnabled = false
    #else
      let image = state.picture ?? SceneImageView(nodeId: nodeId, frame: bounds)
    #endif
    state.picture = image
    state.place()
    let loaded: (CGSize?) -> Void = { [weak self, weak image] size in
      guard let self, let image, let poster, poster.picture === image else { return }
      poster.loaded = size != nil
      poster.place()
    }
    #if os(iOS)
      image.configure(
        source: source, kind: kind, fit: fit, tint: nil, label: "", loader: loader,
        onNatural: loaded)
    #else
      image.configure(
        source: source, kind: kind, fit: fit, tint: nil, label: "",
        scale: window?.backingScaleFactor ?? 2, loader: loader, onNatural: loaded)
    #endif
  }
}

@MainActor func forgetPoster(_ view: SceneVideoView) {
  view.poster?.clear()
  view.poster = nil
}
@MainActor func movePoster(_ view: SceneVideoView) { view.poster?.start() }
@MainActor func placePoster(_ view: SceneVideoView) { view.poster?.place() }
