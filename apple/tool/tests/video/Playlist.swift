import AVKit

/// Observe the item before layout or a presentation-size callback can repair it.
@MainActor func queuedResolution(_ mount: () -> Void) -> CGSize {
  let selector = #selector(AVQueuePlayer.insert(_:after:))
  let method = class_getInstanceMethod(AVQueuePlayer.self, selector)!
  typealias Insert = @convention(c) (AVQueuePlayer, Selector, AVPlayerItem, AVPlayerItem?) -> Void
  let original = method_getImplementation(method)
  let insert = unsafeBitCast(original, to: Insert.self)
  var observed: CGSize?
  let record: @convention(block) (AVQueuePlayer, AVPlayerItem, AVPlayerItem?) -> Void = {
    queue, item, previous in
    if (item.asset as? AVURLAsset)?.url.path == "/mount/master.m3u8" {
      observed = item.preferredMaximumResolution
    }
    insert(queue, selector, item, previous)
  }
  let hook = imp_implementationWithBlock(record)
  method_setImplementation(method, hook)
  defer {
    method_setImplementation(method, original)
    imp_removeBlock(hook)
  }
  mount()
  guard let observed else { fatalError("the applier did not queue the playlist") }
  return observed
}

@MainActor func checkPlaylist(_ stream: SceneVideoView, scale: CGFloat) {
  let film = CGSize(width: 640, height: 360)
  let box = CGSize(width: 100, height: 150)
  func pixels(_ fit: UInt32) -> CGSize {
    videoResolution(box: box, scale: 2, fit: fit, picture: film)
  }
  precondition(pixels(0) == CGSize(width: 200, height: 113))
  precondition(pixels(1) == CGSize(width: 200, height: 300))
  precondition(pixels(2) == pixels(0))
  precondition(pixels(3) == CGSize(width: 534, height: 300))
  precondition(pixels(4) == CGSize(width: 1280, height: 720))
  precondition(pixels(5) == pixels(0))
  for fit: UInt32 in [4, 5] {
    let large = CGSize(width: 1920, height: 1080)
    precondition(videoResolution(box: large, scale: 1, fit: fit, picture: film) == large)
  }

  stream.frame.size = CGSize(width: 200 / scale, height: 300 / scale)
  stream.configure(
    source: "PLAYLIST_BASE/small/master.m3u8", flags: 4, fit: 2, label: "",
    viewport: (.zero, scale))
  let player = stream.player!
  let item = player.currentItem!
  precondition(
    item.preferredMaximumResolution == CGSize(width: 200, height: 300),
    "missing initial video resolution")
  let deadline = Date().addingTimeInterval(10)
  while !(player.currentTime().seconds > 0 && item.presentationSize == film
    && item.preferredMaximumResolution == pixels(2))
  {
    precondition(
      Date() < deadline && item.error == nil,
      "waiting for 360p, \(item.presentationSize), \(item.preferredMaximumResolution), \(String(describing: item.error))"
    )
    RunLoop.main.run(until: Date().addingTimeInterval(0.01))
  }
  stream.frame.size = CGSize(width: 1920 / scale, height: 1080 / scale)
  stream.updateVideoLayout()
  precondition(item.preferredMaximumResolution == CGSize(width: 1920, height: 1080))
  precondition(player.currentItem === item)
  let request = videoStartRequest(URL(string: "PLAYLIST_BASE")!)
  precondition(!request.allowsConstrainedNetworkAccess && !request.allowsExpensiveNetworkAccess)
  func play(_ name: String, best: Bool = false, loop: Bool = false) {
    let viewport = stream.frame.size
    if name == "tiny" { stream.frame.size = .zero }
    let flags: UInt32 = 4 | (loop ? 2 : 0) | (best ? 1 << 11 : 0)
    stream.configure(
      source: "PLAYLIST_BASE/\(name)/master.m3u8", flags: flags, fit: 2,
      label: "", viewport: (viewport, scale))
    let next = stream.player!
    let until = Date().addingTimeInterval(15)
    while next.currentItem == nil {
      precondition(Date() < until, "waiting for the master playlist")
      RunLoop.main.run(until: Date().addingTimeInterval(0.02))
    }
    let current = next.currentItem!
    while !(next.currentTime().seconds > 0 && current.presentationSize.width > 0) {
      precondition(
        Date() < until && current.error == nil,
        "waiting for \(name), \(String(describing: current.error))")
      RunLoop.main.run(until: Date().addingTimeInterval(0.01))
    }
    if best && name != "encrypted" {
      precondition(current.startsOnFirstEligibleVariant)
      if name == "best" {
        stream.resumeOrdinaryVideo()
        precondition(next.currentItem !== current)
        precondition((next.currentItem!.asset as? AVURLAsset)?.url.scheme == "http")
      }
      return
    }
    precondition(!current.startsOnFirstEligibleVariant)
    precondition((current.asset as? AVURLAsset)?.url.scheme == "http")
  }
  func waitFor(_ description: String, _ ready: () -> Bool) {
    let deadline = Date().addingTimeInterval(10)
    while !ready() {
      precondition(Date() < deadline, "waiting for \(description)")
      RunLoop.main.run(until: Date().addingTimeInterval(0.01))
    }
  }
  let best: UInt32 = 1 << 11
  stream.configure(source: "PLAYLIST_BASE/retire/master.m3u8", flags: best | 4, fit: 2, label: "")
  let retired = stream.player!
  precondition(preparingVideo(stream.player))
  #if os(iOS)
    stream.stop(keepingDisplay: true)
  #else
    stream.stopPlayback()
  #endif
  precondition(!preparingVideo(Optional(retired)))
  var checked = false
  Task { @MainActor in
    func master(_ name: String) async throws -> Data? {
      try await videoMaster(URL(string: "PLAYLIST_BASE/\(name)/master.m3u8")!)
    }
    let body = try! await master("ranges")!
    precondition(videoMasterRange(body, offset: 1, length: 3, toEnd: false) == Data("EXT".utf8))
    precondition(videoMasterRange(body, offset: 5, length: 1, toEnd: true) == body.dropFirst(5))
    precondition(videoMasterRange(body, offset: .max, length: .max, toEnd: false) == nil)
    let address = URL(string: "PLAYLIST_BASE/ranges/master.m3u8")!
    for (budget, height) in [(5_999_999.0, 360), (6_000_000.0, 1080)] {
      let data = try! await videoMaster(address, budget: budget)!
      let first = String(decoding: data, as: UTF8.self).split(separator: "\n")[2]
      precondition(first.hasSuffix("/\(height).m3u8"))
    }
    for name in ["live", "many"] {
      let result = try! await master(name)
      precondition(result == nil)
    }
    for name in ["redirect", "oversize"] {
      let result = try? await master(name)
      precondition(result == nil)
    }
    checked = true
  }
  waitFor("playlist checks") { checked }
  precondition(retired.currentItem == nil)
  let history = VideoRates()
  for invalid in [-1.0, 0, .infinity, .nan] { history.record(invalid, at: 0) }
  precondition(history.budget(at: 0) == nil)
  history.record(100, at: 0)
  for _ in 1...3 { history.record(20, at: 1) }
  precondition(history.budget(at: 29) == 85)
  history.record(20, at: 2)
  precondition(history.budget(at: 29) == 17)
  precondition(history.budget(at: 32) == nil)

  let rates = VideoRates.of(stream)!
  #if os(iOS)
    let other = SessionView()
    let sibling = SceneVideoView(frame: .zero)
    let neighbor = SceneVideoView(frame: .zero)
  #else
    let other = SessionView(planData: Data(), startURL: "", frame: .zero)
    let sibling = SceneVideoView(nodeId: 1)
    let neighbor = SceneVideoView(nodeId: 2)
  #endif
  shareVideoRates(sibling, other)
  shareVideoRates(neighbor, other)
  let shared = VideoRates.of(sibling)!
  precondition(shared !== rates && shared === VideoRates.of(neighbor))
  func budget() -> Double? { rates.budget(at: ProcessInfo.processInfo.systemUptime) }
  precondition(budget() == nil)
  play("limited", best: true, loop: true)
  waitFor("slow transfer") { budget() != nil }
  play("second", best: true)
  waitFor("fast transfer") { (budget() ?? 0) >= 6_000_000 }
  play("recovered", best: true)
  let pending = "PLAYLIST_BASE/pending/master.m3u8"
  stream.configure(source: pending, flags: best | 5, fit: 2, label: "")
  let preparing = stream.player!
  precondition(preparing.currentItem == nil)
  stream.configure(source: pending, flags: best | 7, fit: 2, label: "", position: 0.75)
  func atTarget() -> Bool {
    preparing.currentItem?.status == .readyToPlay && stream.resumeAt == nil
      && abs(preparing.currentTime().seconds - 0.75) < 0.05
  }
  waitFor("a seek into the first loop") { preparing.items().count > 1 && atTarget() }
  precondition((preparing.currentItem?.asset as? AVURLAsset)?.url.scheme == "exact-http")
  stream.resumeOrdinaryVideo()
  waitFor("the ordinary loop at the same position") { preparing.items().count > 1 && atTarget() }
  precondition((preparing.currentItem?.asset as? AVURLAsset)?.url.scheme == "http")

  play("large")
  play("best", best: true)
  play("slow", best: true)
  stream.frame.size = CGSize(width: 200 / scale, height: 300 / scale)
  play("tiny", best: true)
  stream.frame.size = CGSize(width: 200 / scale, height: 300 / scale)
  play("encrypted", best: true)
  let screen = CGSize(width: 1920 / scale, height: 1080 / scale)
  #if os(macOS)
    let replacementQueue = stream.player!
    let saved = replacementQueue.currentItem!
    let next = AVPlayerItem(url: URL(string: "PLAYLIST_BASE/ready/master.m3u8")!)
    replacementQueue.replaceCurrentItem(with: next)
    let ready = Date().addingTimeInterval(10)
    while next.status != .readyToPlay {
      precondition(Date() < ready)
      RunLoop.main.run(until: Date().addingTimeInterval(0.01))
    }
    precondition(saved.status == .readyToPlay)
    saved.preferredMaximumResolution = .zero
    replacementQueue.replaceCurrentItem(with: saved)
    while saved.preferredMaximumResolution != pixels(2) {
      precondition(Date() < ready, "no limit on a ready replacement")
      RunLoop.main.run(until: Date().addingTimeInterval(0.01))
    }
  #endif
  stream.configure(source: "PLAYLIST_BASE/loop/master.m3u8", flags: 39, fit: 2, label: "")
  let queue = stream.player!
  let until = Date().addingTimeInterval(10)
  while queue.items().count < 2 || queue.currentItem?.presentationSize != film {
    precondition(Date() < until, "waiting for the next loop")
    RunLoop.main.run(until: Date().addingTimeInterval(0.01))
  }
  func checkLimit(_ expected: CGSize) {
    precondition(stream.resolution.template!.preferredMaximumResolution == expected)
    for item in queue.items() { precondition(item.preferredMaximumResolution == expected) }
  }
  stream.updateResolution()
  let inline = pixels(2)
  checkLimit(inline)
  #if os(iOS)
    let controller = stream.controls as! AVPlayerViewController
    controller.view.layoutIfNeeded()
    let overlay = controller.contentOverlayView!
    overlay.bounds.size.width += 10
    overlay.layoutIfNeeded()
    checkLimit(inline)
    let transition = VideoTransition()
    let delegate = controller.delegate!
    delegate.playerViewController!(
      controller, willBeginFullScreenPresentationWithAnimationCoordinator: transition)
    checkLimit(.zero)
    transition.finish()
    delegate.playerViewController!(
      controller, willEndFullScreenPresentationWithAnimationCoordinator: transition)
    checkLimit(.zero)
    transition.finish()
  #else
    let face = stream.controls as! AVPlayerView
    face.delegate!.playerViewWillEnterFullScreen!(face)
    checkLimit(.zero)
    face.setFrameSize(screen)
    stream.updateResolution()
    checkLimit(.zero)
    face.delegate!.playerViewDidExitFullScreen!(face)
  #endif
  checkLimit(inline)
  stream.floating = true
  checkLimit(.zero)
  stream.floating = false
  checkLimit(inline)
  #if os(iOS)
    if #available(iOS 17, *) {
      stream.traitOverrides.displayScale = 2 * scale
      stream.updateTraitsIfNeeded()
      checkLimit(CGSize(width: 400, height: 225))
      stream.traitOverrides.remove(UITraitDisplayScale.self)
      stream.updateTraitsIfNeeded()
      checkLimit(inline)
    }
  #endif
  stream.frame.size = screen
  stream.updateVideoLayout()
  // A replica can arrive after the current item already has the right preference.
  queue.items().last!.preferredMaximumResolution = .zero
  stream.updateResolution()
  let first = queue.currentItem!
  queue.play()
  let boundary = Date().addingTimeInterval(10)
  while queue.currentItem === first || queue.items().count < 2 {
    precondition(Date() < boundary, "waiting for the loop boundary")
    RunLoop.main.run(until: Date().addingTimeInterval(0.05))
  }
  for copy in queue.items() {
    precondition(copy.preferredMaximumResolution == CGSize(width: 1920, height: 1080))
  }
  let bounds = [0.5, 1.5].map { String($0.bitPattern, radix: 16) }
  let clip = (["PLAYLIST_BASE/clip/master.m3u8"] + bounds).joined(separator: "\0")
  stream.configure(source: clip, flags: best | 1029, fit: 2, label: "")
  let part = stream.player!
  waitFor("the start of the clip") {
    part.currentItem?.status == .readyToPlay && stream.resumeAt == nil
      && abs(part.currentTime().seconds - 0.5) < 0.05
  }
  precondition(abs(part.currentItem!.forwardPlaybackEndTime.seconds - 1.5) < 0.01)
  #if os(iOS)
    try! AVAudioSession.sharedInstance().setCategory(.ambient)
    stream.configure(source: "PLAYLIST_BASE/audio/master.m3u8", flags: best, fit: 2, label: "")
    waitFor("audible playback") { stream.player!.currentTime().seconds > 0 }
    precondition(AVAudioSession.sharedInstance().category == .playback)
  #endif
  stream.removeFromSuperview()
}

#if os(iOS)
  @MainActor private final class VideoTransition: NSObject, UIViewControllerTransitionCoordinator {
    var isAnimated = true
    var presentationStyle = UIModalPresentationStyle.fullScreen
    var initiallyInteractive = false
    var isInterruptible = true
    var isInteractive = false
    var isCancelled = false
    var transitionDuration = 0.3
    var percentComplete: CGFloat = 0
    var completionVelocity: CGFloat = 1
    var completionCurve = UIView.AnimationCurve.linear
    var containerView = UIView()
    var targetTransform = CGAffineTransform.identity
    func viewController(forKey key: UITransitionContextViewControllerKey) -> UIViewController? {
      nil
    }
    func view(forKey key: UITransitionContextViewKey) -> UIView? { nil }
    typealias Callback = (UIViewControllerTransitionCoordinatorContext) -> Void
    private var completion: Callback?
    func animate(alongsideTransition animation: Callback?, completion: Callback?) -> Bool {
      self.completion = completion
      return true
    }
    func finish() { completion?(self) }
    func animateAlongsideTransition(in view: UIView?, animation: Callback?, completion: Callback?)
      -> Bool
    { false }
    func notifyWhenInteractionEnds(_ handler: @escaping Callback) {}
    func notifyWhenInteractionChanges(_ handler: @escaping Callback) {}
  }
#endif
