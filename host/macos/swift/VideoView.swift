import AVFoundation
import AppKit
import Foundation
import QuartzCore

/// Native macOS `<video>` player view (`LLP 1042`, `LLP 1252` Slice 3, `P9` opt-in, `P12` session-owned).
/// Hosts an `AVPlayerLayer` sublayer preserving `object-fit` `fill`, `contain`, `cover`, `none`,
/// and `scale-down`, and loading bundled `.mp4`/`.m4v` from `Contents/Resources/`.
/// A plan that can show `controls` links AVKit's inline transport through `Links.swift`.
final class SceneVideoView: NSView, MacBorderSurface {
  var edgeLayers: MacBorderLayers?
  var nodeId: UInt32
  var incarnation: UInt64 = 1
  let playerLayer = AVPlayerLayer()
  private let snapshotStillLayer = CALayer()
  private(set) var player: AVQueuePlayer?
  /// AVKit's player view while the video shows native controls.
  var controls: NSView?
  /// A disabled or inert video, or one without pointer events, hands the transport no click.
  var blocked = false
  private var wantsControls = false
  private var looper: AVPlayerLooper?
  private var currentItemObserver: NSKeyValueObservation?
  private var sizeObserver: NSKeyValueObservation?
  /// The playhead to give the next current item after a change to `loop`.
  private var resumeAt: CMTime?
  private(set) var source = ""
  private var isBundled = false
  private var isPaused = true
  private var isLooping = false
  private var isMuted = true
  private var fit: UInt32 = 0
  private var resolvedAssetURL: URL?
  private var boxPaint: ExactScenePaint?
  var axHidden: Bool = false

  init(nodeId: UInt32, frame: NSRect = .zero) {
    self.nodeId = nodeId
    super.init(frame: frame)
    wantsLayer = true
    layer?.masksToBounds = true
    snapshotStillLayer.contentsGravity = .resizeAspect
    snapshotStillLayer.actions = [
      "position": NSNull(), "bounds": NSNull(), "frame": NSNull(), "contents": NSNull(),
    ]
    playerLayer.videoGravity = .resizeAspect
    playerLayer.frame = bounds
    playerLayer.actions = ["position": NSNull(), "bounds": NSNull(), "frame": NSNull()]
    layer?.addSublayer(snapshotStillLayer)
    layer?.addSublayer(playerLayer)
  }

  required init?(coder: NSCoder) {
    preconditionFailure("create SceneVideoView programmatically")
  }

  // AppKit releases the transport's view with this one.
  deinit {
    releasePlayer()
  }

  override var isFlipped: Bool { true }
  // The picture passes clicks through. AVKit's transport takes its own.
  override func hitTest(_ point: NSPoint) -> NSView? {
    blocked ? nil : controls?.hitTest(convert(point, from: superview))
  }

  func resetForRecycle(newId: UInt32) {
    nodeId = newId
    incarnation &+= 1
    stopPlayback()
    source = ""
    resolvedAssetURL = nil
    boxPaint = nil
    applyBoxChrome()
    isBundled = false
    isPaused = true
    isLooping = false
    isMuted = true
    fit = 0
    axHidden = false
    setAccessibilityLabel(nil)
    setAccessibilityIdentifier("")
    appearance = nil
  }

  func stopPlayback() {
    releasePlayer()
    placePicture()
  }

  private func releasePlayer() {
    currentItemObserver?.invalidate()
    currentItemObserver = nil
    sizeObserver?.invalidate()
    sizeObserver = nil
    looper?.disableLooping()
    looper = nil
    player?.pause()
    player?.removeAllItems()
    playerLayer.player = nil
    player = nil
    resumeAt = nil
    snapshotStillLayer.contents = nil
  }

  func configure(
    source: String, flags: UInt32, fit: UInt32, label: String, paint: ExactScenePaint? = nil
  ) {
    let paused = (flags & (1 << 0)) != 0
    let loop = (flags & (1 << 1)) != 0
    let muted = (flags & (1 << 2)) != 0
    let bundled = (flags & (1 << 4)) != 0
    let showsControls = (flags & (1 << 5)) != 0

    boxPaint = paint
    applyBoxChrome()
    setAccessibilityLabel(label.isEmpty ? nil : label)
    setAccessibilityRole(.group)
    let layoutChanged = self.fit != fit || wantsControls != showsControls
    let sourceChanged = self.source != source || self.isBundled != bundled
    let loopChanged = self.isLooping != loop
    let pausedChanged = self.isPaused != paused
    let mutedChanged = self.isMuted != muted
    self.fit = fit
    wantsControls = showsControls
    self.isPaused = paused
    self.isLooping = loop
    self.isMuted = muted
    if sourceChanged {
      self.source = source
      self.isBundled = bundled
      rebuildPlayer()
      return
    }
    if loopChanged { requeue() }
    if layoutChanged { updateVideoLayout() }
    // The transport owns play state and volume between authored changes.
    guard let player else { return }
    if mutedChanged { player.isMuted = muted }
    if pausedChanged {
      if paused { player.pause() } else { player.play() }
    }
  }

  private func applyBoxChrome() {
    guard let layer else { return }
    CATransaction.begin()
    CATransaction.setDisableActions(true)
    defer { CATransaction.commit() }
    applySurfacePaint(boxPaint, dark: macViewIsDark(self), clampRadius: true)
    layer.masksToBounds = true
  }

  /// Populate `snapshotStillLayer` synchronously with the current (or first) decoded video frame
  /// before `NSView.cacheDisplay` runs, since macOS `AVPlayerLayer` IOSurface frames are not
  /// captured by software `cacheDisplay` (`Wave 5c V1`).
  func prepareForSnapshot() {
    applyBoxChrome()
    guard let url = resolvedAssetURL, url.isFileURL else {
      snapshotStillLayer.contents = nil
      return
    }
    let asset = AVURLAsset(url: url)
    let gen = AVAssetImageGenerator(asset: asset)
    gen.appliesPreferredTrackTransform = true
    gen.requestedTimeToleranceBefore = .zero
    gen.requestedTimeToleranceAfter = CMTime(seconds: 0.25, preferredTimescale: 600)
    let at = player?.currentTime() ?? .zero
    let targetTime = at.isValid && at.isNumeric && at.seconds > 0 ? at : .zero
    if let cg = try? gen.copyCGImage(at: targetTime, actualTime: nil) {
      CATransaction.begin()
      CATransaction.setDisableActions(true)
      snapshotStillLayer.contents = cg
      updateVideoLayout()
      CATransaction.commit()
    }
  }

  private func resolveURL() -> URL? {
    guard !source.isEmpty else { return nil }
    if !isBundled {
      guard let url = URL(string: source),
        let scheme = url.scheme?.lowercased(),
        scheme == "https" || scheme == "http",
        let host = url.host, !host.isEmpty
      else { return nil }
      return url
    }
    var rel = source.trimmingCharacters(in: .whitespacesAndNewlines)
    while rel.hasPrefix("./") { rel.removeFirst(2) }
    while rel.hasPrefix("/") { rel.removeFirst() }
    guard !rel.isEmpty, !rel.contains("\\"), !rel.contains("%") else { return nil }
    let segments = rel.split(separator: "/", omittingEmptySubsequences: false)
    guard
      !segments.contains(where: {
        $0.isEmpty || $0 == "." || $0 == ".." || $0.hasPrefix(".")
      })
    else { return nil }
    let lower = rel.lowercased()
    guard lower.hasSuffix(".mp4") || lower.hasSuffix(".m4v") else { return nil }
    guard let resDir = Bundle.main.resourceURL else { return nil }
    let path = rel.hasPrefix("assets/") ? rel : "assets/\(rel)"
    let assetsRoot =
      resDir
      .appendingPathComponent("assets")
      .resolvingSymlinksInPath()
      .standardizedFileURL
    let candidate =
      resDir
      .appendingPathComponent(path)
      .resolvingSymlinksInPath()
      .standardizedFileURL
    guard candidate.path.hasPrefix(assetsRoot.path + "/") else { return nil }
    return FileManager.default.fileExists(atPath: candidate.path) ? candidate : nil
  }

  private func observeItem(_ item: AVPlayerItem?) {
    sizeObserver?.invalidate()
    sizeObserver = nil
    guard let item else { return }
    if let resumeAt {
      self.resumeAt = nil
      item.seek(to: resumeAt, toleranceBefore: .zero, toleranceAfter: .zero, completionHandler: nil)
    }
    sizeObserver = item.observe(\.presentationSize, options: [.initial, .new]) { [weak self] _, _ in
      DispatchQueue.main.async { self?.updateVideoLayout() }
    }
  }

  private func rebuildPlayer() {
    stopPlayback()
    resolvedAssetURL = resolveURL()
    guard let url = resolvedAssetURL else { return }
    let queuePlayer = AVQueuePlayer()
    queuePlayer.isMuted = isMuted
    fillQueue(queuePlayer, url)
    player = queuePlayer
    currentItemObserver = queuePlayer.observe(\.currentItem, options: [.initial, .new]) {
      [weak self] qPlayer, _ in
      DispatchQueue.main.async {
        guard let self, self.player === qPlayer else { return }
        self.observeItem(qPlayer.currentItem)
      }
    }
    updateVideoLayout()
    if !isPaused { queuePlayer.play() }
  }

  private func fillQueue(_ queuePlayer: AVQueuePlayer, _ url: URL) {
    // Keep a finished item so that the transport can replay it.
    queuePlayer.actionAtItemEnd = isLooping ? .advance : .pause
    let item = AVPlayerItem(url: url)
    if isLooping {
      looper = AVPlayerLooper(player: queuePlayer, templateItem: item)
    } else {
      queuePlayer.insert(item, after: nil)
    }
  }

  /// Change looping under the live player, which keeps its rate, mute and volume. A looper
  /// fills the queue later, so the item that becomes current takes the playhead. A change
  /// that arrives before that item keeps the playhead already held for it.
  private func requeue() {
    guard let player, let url = resolvedAssetURL else { return }
    let time = player.currentTime()
    if resumeAt == nil, time.isNumeric { resumeAt = time }
    looper?.disableLooping()
    looper = nil
    player.removeAllItems()
    fillQueue(player, url)
  }

  override func layout() {
    super.layout()
    if boxPaint != nil { applyBoxChrome() }
    updateVideoLayout()
  }

  private func updateVideoLayout() {
    CATransaction.begin()
    CATransaction.setDisableActions(true)
    defer { CATransaction.commit() }
    let natural = player?.currentItem?.presentationSize ?? .zero
    let hasIntrinsic =
      natural.width > 0 && natural.height > 0 && natural.width.isFinite && natural.height.isFinite
    let centeredIntrinsicFrame = CGRect(
      x: bounds.midX - natural.width * 0.5,
      y: bounds.midY - natural.height * 0.5,
      width: natural.width,
      height: natural.height)
    switch fit {
    case 1:  // fill
      playerLayer.videoGravity = .resize
      playerLayer.frame = bounds
      snapshotStillLayer.contentsGravity = .resize
      snapshotStillLayer.frame = bounds
    case 3:  // cover
      playerLayer.videoGravity = .resizeAspectFill
      playerLayer.frame = bounds
      snapshotStillLayer.contentsGravity = .resizeAspectFill
      snapshotStillLayer.frame = bounds
    case 4:  // none (natural unscaled points centered and clipped to bounds)
      playerLayer.videoGravity = .resizeAspect
      playerLayer.frame = hasIntrinsic ? centeredIntrinsicFrame : bounds
      snapshotStillLayer.contentsGravity = .center
      snapshotStillLayer.frame = bounds
    case 5:  // scale-down
      playerLayer.videoGravity = .resizeAspect
      if hasIntrinsic && natural.width <= bounds.width && natural.height <= bounds.height {
        playerLayer.frame = centeredIntrinsicFrame
        snapshotStillLayer.contentsGravity = .center
        snapshotStillLayer.frame = bounds
      } else {
        playerLayer.frame = bounds
        snapshotStillLayer.contentsGravity = .resizeAspect
        snapshotStillLayer.frame = bounds
      }
    default:  // contain
      playerLayer.videoGravity = .resizeAspect
      playerLayer.frame = bounds
      snapshotStillLayer.contentsGravity = .resizeAspect
      snapshotStillLayer.frame = bounds
    }
    placePicture()
  }

  /// Give the picture to AVKit's view while it shows controls and take it back afterwards.
  private func placePicture() {
    presentMacVideoControls(self, wantsControls)
    guard controls == nil, let layer else {
      // AVKit's view lies below this layer's sublayers, where a still would cover it.
      snapshotStillLayer.contents = nil
      return
    }
    if playerLayer.superlayer !== layer {
      layer.insertSublayer(playerLayer, above: snapshotStillLayer)
    }
    if playerLayer.player !== player { playerLayer.player = player }
  }

  override func isAccessibilityElement() -> Bool {
    !axHidden && !(accessibilityLabel() ?? "").isEmpty
  }
}
