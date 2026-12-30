import AVKit

private final class VideoWindow: NSWindow {
  var scale: CGFloat = 2
  override var backingScaleFactor: CGFloat { scale }
}

extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView, macCoreOffMain == expectsWorker else {
      fatalError("missing window or wrong list owner")
    }
    func find(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func video(_ name: String) -> SceneVideoView? {
      find(name).flatMap { host.views[$0] as? SceneVideoView }
    }
    func transport(_ view: SceneVideoView) -> AVPlayerView? {
      view.subviews.compactMap { $0 as? AVPlayerView }.first
    }
    func hit(_ view: SceneVideoView) -> NSView? {
      let centre = NSPoint(x: view.bounds.midX, y: view.bounds.midY)
      return view.hitTest(view.convert(centre, to: view.superview))
    }
    func until(_ label: @autoclosure () -> String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(10)
      while true {
        window.layoutIfNeeded()
        if ready() { return }
        if Date() > deadline {
          fatalError("waiting for \(label()), \(host.testIds.values.sorted())")
        }
        RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.01))
      }
    }
    func press(_ name: String) {
      guard let id = find(name), host.performAccessiblePress(id) else {
        fatalError("press \(name) refused")
      }
    }
    func still(_ view: SceneVideoView) -> Any? {
      prepareMacVideoSnapshot(view)
      return view.layer?.sublayers?.first?.contents
    }
    func ready(_ name: String) -> SceneVideoView {
      until(name) { video(name)?.player?.currentItem?.status == .readyToPlay }
      return video(name)!
    }

    // `controls=false` keeps the picture on the view's own layer and passes clicks through.
    let plain = ready("plain")
    precondition(plain.player?.currentItem?.preferredMaximumResolution == .zero)
    let id = find("playlist")!
    let stream = SceneVideoView(nodeId: id)
    let initial = queuedResolution {
      precondition(configureMacVideoView(stream, host, id, host.snapshot!, nil, false, false))
    }
    let scale = window.backingScaleFactor
    precondition(initial == CGSize(width: 96 * scale, height: 54 * scale), "queued \(initial)")
    window.contentView!.addSubview(stream)
    precondition(stream.player!.currentItem!.preferredMaximumResolution == initial)
    stream.frame.size = CGSize(width: 96, height: 54)
    stream.updateResolution()
    let item = stream.player!.currentItem!
    let detached = NSScreen.main?.backingScaleFactor ?? 2
    precondition(
      item.preferredMaximumResolution == CGSize(width: 96 * detached, height: 54 * detached))
    let other = VideoWindow(
      contentRect: stream.bounds, styleMask: .borderless, backing: .buffered, defer: false)
    other.contentView!.addSubview(stream)
    precondition(item.preferredMaximumResolution == CGSize(width: 192, height: 108))
    other.scale = 1
    stream.viewDidChangeBackingProperties()
    precondition(item.preferredMaximumResolution == CGSize(width: 96, height: 54))
    window.contentView!.addSubview(stream)
    checkPlaylist(stream, scale: window.backingScaleFactor)
    stream.stopPlayback()
    guard transport(plain) == nil, plain.controls == nil, hit(plain) == nil,
      plain.playerLayer.superlayer === plain.layer, plain.playerLayer.player === plain.player
    else { fatalError("a video without controls shows a transport") }
    until("first volume, speed and time") {
      guard let player = plain.player else { return false }
      return player.volume == 0.5 && player.defaultRate == 2 && player.rate == 0
        && abs(player.currentTime().seconds - 3) < 0.1
    }
    // Change loop in the same turn as a seek, while the old item still reports three seconds.
    for loop: UInt32 in [0, 2] {
      plain.configure(
        source: plain.source, flags: 1 | 4 | 16 | loop, fit: 0, label: "", volume: 0.5,
        rate: 2, position: 6)
    }
    until("loop after a seek to six seconds, at \(plain.player?.currentTime().seconds ?? -1)") {
      guard let player = plain.player, player.currentItem?.status == .readyToPlay else {
        return false
      }
      return player.actionAtItemEnd == .advance && abs(player.currentTime().seconds - 6) < 0.1
    }

    // A video without pointer events, a disabled one and one in an inert subtree hand the
    // transport no click, and the last takes clicks while its ancestor is not inert.
    for name in ["untouchable", "disabled", "frozen"] {
      let view = ready(name)
      until("\(name) transport") { transport(view) != nil }
      guard hit(view) == nil else { fatalError("the \(name) video takes a click") }
    }
    // Pointer events gate only the pointer, so a video without them keeps its transport for
    // assistive technology and the keyboard. A disabled video's transport answers neither, and
    // neither does an inert one's.
    func focuses(_ view: SceneVideoView) -> Bool {
      let face = transport(view)!
      defer { _ = window.makeFirstResponder(nil) }
      _ = window.makeFirstResponder(face)
      return (window.firstResponder as? NSView)?.isDescendant(of: face) == true
    }
    for (name, usable) in [("untouchable", true), ("disabled", false)] {
      let view = video(name)!
      let button = NSButton(title: "Playback", target: nil, action: nil)
      transport(view)!.contentOverlayView!.addSubview(button)
      defer { button.removeFromSuperview() }
      func includesButton(_ children: [Any]?) -> Bool {
        children?.contains { ($0 as AnyObject) === button.cell } == true
      }
      guard includesButton(host.accessibilityChildren()) == usable,
        includesButton(view.accessibilityChildren()) == usable,
        usable || !includesButton(view.accessibilityVisibleChildren()),
        usable || !includesButton(view.accessibilityChildrenInNavigationOrder())
      else { fatalError("the \(name) video's playback controls are exposed: \(!usable)") }
      _ = window.makeFirstResponder(button)
      guard (window.firstResponder === button) == usable else {
        fatalError("wrong focus on \(name) button")
      }
      _ = window.makeFirstResponder(nil)
      guard focuses(view) == usable else {
        fatalError("the \(name) video's playback controls take key focus: \(!usable)")
      }
    }
    host.rebuildKeyViewLoopIfNeeded()
    let lastButton = host.views[find("thaw")!]!
    window.selectKeyView(following: lastButton)
    guard let next = transport(video("untouchable")!), lastButton.nextKeyView === next,
      (window.firstResponder as? NSView)?.isDescendant(of: next) == true
    else { fatalError("Tab skipped the transport without pointer events") }
    _ = window.makeFirstResponder(nil)
    guard !focuses(video("frozen")!) else {
      fatalError("the inert video's playback controls take key focus")
    }
    let frozen = video("frozen")!
    let hidden = ready("hidden")
    // AVKit hides idle controls. Keep a native button in each overlay so the
    // test can follow its cell through changes to inert and aria-hidden.
    let markers = [frozen, hidden].map { view in
      let button = NSButton(title: "Playback", target: nil, action: nil)
      transport(view)!.contentOverlayView!.addSubview(button)
      return (view, button)
    }
    func checkTransport(_ exposed: Bool) {
      guard hit(hidden)?.isDescendant(of: transport(hidden)!) == true else {
        fatalError("aria-hidden blocked a click")
      }
      for (view, button) in markers {
        func includesButton(_ children: [Any]?) -> Bool {
          children?.contains { ($0 as AnyObject) === button.cell } == true
        }
        guard includesButton(host.accessibilityChildren()) == exposed,
          includesButton(view.accessibilityChildren()) == exposed,
          exposed || !includesButton(view.accessibilityVisibleChildren()),
          exposed || !includesButton(view.accessibilityChildrenInNavigationOrder())
        else {
          fatalError("wrong playback control exposure for \(view.nodeId), expected \(exposed)")
        }
      }
    }
    checkTransport(false)
    press("thaw")
    until("thawed transport") { hit(frozen)?.isDescendant(of: transport(frozen)!) == true }
    checkTransport(true)
    let thawed = transport(frozen)!
    _ = window.makeFirstResponder(thawed)
    guard (window.firstResponder as? NSView)?.isDescendant(of: thawed) == true else {
      fatalError("the thawed transport did not take focus")
    }
    press("thaw")
    until("frozen transport") { hit(frozen) == nil }
    guard (window.firstResponder as? NSView)?.isDescendant(of: thawed) != true else {
      fatalError("the transport kept focus after its ancestor became inert")
    }
    guard window.firstResponder === host else {
      fatalError("disabling playback controls lost document focus")
    }
    checkTransport(false)
    for (_, button) in markers { button.removeFromSuperview() }

    let probe = SceneVideoView(nodeId: 0)
    host.addSubview(probe)
    let loader = macWindowImages(host).loader
    func show() {
      probe.showPoster("assets/cover.png", kind: 1, fit: 2, loader: loader)
    }
    show()
    if probe.subviews.contains(where: { $0 is SceneImageView }) {
      fatalError("poster before layout")
    }
    probe.frame = CGRect(x: 0, y: 0, width: 160, height: 90)
    until("poster after layout") {
      probe.subviews.contains { ($0 as? SceneImageView)?.currentImage != nil }
    }
    let clip = "assets/clip.mp4"
    let flags: UInt32 = 1 | 4 | 16 | 32
    func picture() -> SceneImageView? {
      transport(probe)?.contentOverlayView?.subviews.compactMap { $0 as? SceneImageView }.first
    }
    let part = ready("part")
    until("paused part") {
      (part.player?.currentTime().seconds ?? 0) >= 1 && part.playerLayer.isReadyForDisplay
    }
    if !part.subviews.contains(where: { ($0 as? SceneImageView)?.currentImage != nil }) {
      fatalError("startTime removed the paused poster")
    }
    probe.configure(source: clip, flags: flags, fit: 2, label: "")
    show()
    until("poster under controls") { picture()?.currentImage != nil }
    let original = probe.player?.currentItem
    probe.configure(source: clip, flags: flags | 2, fit: 2, label: "")
    show()
    until("loop item") {
      probe.resumeAt == nil && transport(probe)?.isReadyForDisplay == true
        && probe.player?.currentItem !== original
        && probe.player?.currentItem?.status == .readyToPlay
    }
    if picture()?.currentImage == nil { fatalError("loop lost poster") }
    probe.player?.seek(
      to: CMTime(seconds: 2, preferredTimescale: 600),
      toleranceBefore: .zero, toleranceAfter: .zero)
    until("scrub") {
      (probe.player?.currentTime().seconds ?? 0) > 1.9
        && transport(probe)?.isReadyForDisplay == true
    }
    until("scrub removes the poster") { picture() == nil }
    probe.resetForRecycle(newId: 0)
    probe.configure(source: clip, flags: flags, fit: 2, label: "")
    // The host reports a video without a poster too.
    probe.showPoster("", kind: 0, fit: 2, loader: loader)
    probe.player?.play()
    until("late play") { (probe.player?.currentTime().seconds ?? 0) > 0.2 }
    probe.player?.pause()
    show()
    if picture() != nil { fatalError("poster covered a paused frame") }
    func poster() -> SceneImageView? {
      probe.subviews.compactMap { $0 as? SceneImageView }.first
    }
    func author(_ start: Double? = nil, position: Float = -1, covered: Bool = true) {
      probe.resetForRecycle(newId: 0)
      let times = start.map { "\0" + String($0.bitPattern, radix: 16) + "\0" }
      probe.configure(
        source: clip + (times ?? ""), flags: 1 | 4 | 16 | (times == nil ? 0 : 1024), fit: 2,
        label: "", position: position)
      probe.showPoster(covered ? "assets/cover.png" : "", kind: 1, fit: 2, loader: loader)
    }
    func untilReady() {
      until("film behind its poster") {
        probe.player?.currentItem?.status == .readyToPlay
          && probe.playerLayer.isReadyForDisplay && probe.resumeAt == nil
          && (probe.playerLayer.isHidden || poster() == nil)
      }
    }
    func seek(_ seconds: Double) {
      probe.player!.seek(
        to: CMTime(seconds: seconds, preferredTimescale: 600),
        toleranceBefore: .zero, toleranceAfter: .zero)
    }
    // The poster's address arrives after the film played and went back to its first frame.
    author(covered: false)
    untilReady()
    probe.player!.play()
    until("early play") { probe.player!.currentTime().seconds > 0.2 }
    probe.player!.pause()
    seek(0)
    until("the first frame") { probe.player!.currentTime().seconds == 0 }
    show()
    if poster() != nil { fatalError("poster covered a film that had played") }
    author(1, position: 1)
    until("currentTime at startTime removes the poster") {
      probe.playerLayer.isReadyForDisplay && poster() == nil
    }
    author()
    untilReady()
    guard let shown = poster(), (shown.layer?.zPosition ?? 0) < 0 else {
      fatalError("the poster lies above the border layers")
    }
    // A layer that showed a film reports a frame while the next one loads.
    author()
    guard probe.playerLayer.isReadyForDisplay else { fatalError("no frame of the last film") }
    probe.seek(to: 0)
    if poster() == nil { fatalError("the poster left before the next film had a frame") }
    until("a seek to 0 removes the poster") { poster() == nil }
    // The controls move the player without the view.
    for back in [0.5, 0.9] {
      author(1)
      untilReady()
      if poster() == nil { fatalError("startTime removed the poster") }
      seek(back)
      until("a move to \(back) removes the poster") { poster() == nil }
    }
    probe.stopPlayback()
    probe.removeFromSuperview()
    // A bound request shows and retires the transport around one player and playhead.
    let bound = ready("bound")
    guard let player = bound.player, transport(bound) == nil, hit(bound) == nil,
      still(bound) != nil
    else { fatalError("a bound video starts with a transport or draws no still") }
    let heldItem = player.currentItem!
    player.removeAllItems()
    func cover() -> SceneImageView? {
      bound.subviews.compactMap { $0 as? SceneImageView }.first
    }
    until("paused poster covers the first frame") {
      guard let image = cover(), image.currentImage != nil else { return false }
      return image.photoSize.width > bound.bounds.width
        && image.photoSize.height == bound.bounds.height
        && bound.playerLayer.isHidden
    }
    player.insert(heldItem, after: nil)
    until("the paused film stays behind its poster") {
      bound.playerLayer.isReadyForDisplay && cover()?.currentImage != nil
    }
    // Play far enough that a playhead reset to zero cannot pass for the held one.
    press("play")
    until("playing") { player.rate > 0 && player.currentTime().seconds > 0.2 }
    until("film replaces the poster") {
      bound.playerLayer.isReadyForDisplay && !bound.playerLayer.isHidden && cover() == nil
    }
    press("play")
    until("paused") { player.rate == 0 }
    let held = player.currentTime().seconds
    func keepsPlayhead() -> Bool {
      bound.player === player && player.rate == 0
        && abs(player.currentTime().seconds - held) < 0.05
    }
    press("toggle")
    until("transport") { transport(bound) != nil }
    guard let shown = transport(bound), bound.controls === shown, shown.player === player,
      shown.controlsStyle == .inline, !shown.allowsPictureInPicturePlayback,
      !shown.updatesNowPlayingInfoCenter, (shown.layer?.zPosition ?? 0) < 0,
      shown.videoGravity == .resizeAspectFill, shown.frame == bound.bounds,
      bound.playerLayer.player == nil, bound.playerLayer.superlayer == nil,
      hit(bound)?.isDescendant(of: shown) == true
    else { fatalError("the transport does not own the picture and its clicks") }
    // A still above the transport would cover it, and a hidden video takes no click.
    bound.isHidden = true
    let hiddenHit = hit(bound)
    guard !focuses(bound) else { fatalError("a hidden transport took focus") }
    bound.isHidden = false
    guard bound.layer?.sublayers?.first?.contents == nil, still(bound) == nil, hiddenHit == nil
    else { fatalError("a still or a hidden view covers the transport") }
    until("playhead under the transport") { keepsPlayhead() }
    _ = window.makeFirstResponder(shown)
    guard (window.firstResponder as? NSView)?.isDescendant(of: shown) == true else {
      fatalError("shown transport did not take focus")
    }
    press("toggle")
    until("picture") { transport(bound) == nil }
    guard window.firstResponder === host else {
      fatalError("retiring controls lost document focus")
    }
    guard bound.controls == nil, shown.player == nil, shown.superview == nil, hit(bound) == nil,
      bound.playerLayer.player === player, bound.playerLayer.superlayer === bound.layer
    else { fatalError("a retired transport kept the player") }
    until("playhead without the transport") { keepsPlayhead() }

    // An intrinsic fit keeps the view's own picture between AVKit's picture and its transport.
    let first = ready("clip-0")
    until("row transport") { transport(first) != nil }
    guard let rowTransport = transport(first), let rowPlayer = first.player else {
      fatalError("a row video with controls has no transport")
    }
    until("intrinsic picture") {
      first.playerLayer.superlayer === rowTransport.contentOverlayView?.layer
    }
    guard rowTransport.player === rowPlayer, first.playerLayer.player === rowPlayer,
      first.playerLayer.frame.size == CGSize(width: 64, height: 48)
    else { fatalError("an unscaled picture left its natural size") }

    // A departing row gives up its transport, and the row that follows shows none.
    let rows = find("rows")!
    guard scriptAppScroll(host, rows, 2400), scriptAppScrollSettle(host, rows) else {
      fatalError("scroll refused")
    }
    let later = ready("clip-30")
    guard find("clip-0") == nil, rowTransport.player == nil, rowTransport.superview == nil,
      rowPlayer.currentItem == nil, transport(later) == nil, later.controls == nil,
      hit(later) == nil, later.playerLayer.superlayer === later.layer,
      later.playerLayer.player === later.player
    else { fatalError("a departing row kept its transport") }
    let laterPlayer = later.player
    press("mount")
    until("list removed") { find("rows") == nil }
    guard laterPlayer?.currentItem == nil, later.playerLayer.player == nil else {
      fatalError("removed list kept its player")
    }

    // A playhead reset reaches the player after the output that caused it has changed.
    guard keepsPlayhead() else { fatalError("the playhead moved after the transport retired") }

    // Playback and volume set from the transport outlast an authored change to neither,
    // and a finished clip stays in the queue for the transport to replay.
    press("toggle")
    until("transport for playback") { transport(bound) != nil }
    player.play()
    player.isMuted = false
    until("transport playback") { player.rate > 0 }
    press("toggle")
    until("picture during playback") { transport(bound) == nil }
    guard player.rate > 0, !player.isMuted else {
      fatalError("retiring the transport reset its playback")
    }
    player.seek(to: CMTime(seconds: 7.8, preferredTimescale: 600))
    until("end of the clip") { player.rate == 0 || player.currentItem == nil }
    guard player.currentItem != nil else { fatalError("a finished clip left the queue") }

    // A change to `loop` alone keeps the live player with its playhead, rate, mute and volume.
    // At a quarter speed a playhead that restarted from zero stays behind the held one.
    player.seek(
      to: CMTime(seconds: 4, preferredTimescale: 600), toleranceBefore: .zero, toleranceAfter: .zero
    )
    until("rewound") { abs(player.currentTime().seconds - 4) < 0.5 }
    press("play")
    until("authored playback") { player.rate > 0 }
    player.rate = 0.25
    player.volume = 0.34
    func survives(_ end: AVPlayer.ActionAtItemEnd, rate: Float, muted: Bool) -> Bool {
      bound.player === player && player.actionAtItemEnd == end
        && player.currentItem?.status == .readyToPlay && player.currentTime().seconds >= 3.9
        && player.rate == rate && player.isMuted == muted && player.volume == 0.34
    }
    func live() -> String {
      let end = player.actionAtItemEnd.rawValue
      let status = player.currentItem?.status.rawValue ?? -1
      let at = player.currentTime().seconds
      return "end \(end) item \(status) at \(at) rate \(player.rate) muted \(player.isMuted)"
        + " volume \(player.volume) same \(bound.player === player)"
    }
    press("loop")
    until("looping playback, \(live())") { survives(.advance, rate: 0.25, muted: false) }
    press("loop")
    until("playback that ends, \(live())") { survives(.pause, rate: 0.25, muted: false) }
    // Two changes to `loop` can reach the view before AVKit delivers the first one's item.
    // Two calls in one turn of the run loop do that, and end at the authored value.
    // Flags: 1 paused, 2 loop, 4 muted, 16 bundled.
    func changeLoop(_ flags: UInt32...) {
      for value in flags { bound.configure(source: bound.source, flags: value, fit: 3, label: "") }
    }
    changeLoop(4 | 16 | 2, 4 | 16)
    until("loop on and off, \(live())") { survives(.pause, rate: 0.25, muted: false) }
    // An authored pause and mute in the turn that changes `loop` still apply.
    player.isMuted = true
    press("swap")
    until("authored pause and mute, \(live())") { survives(.advance, rate: 0, muted: false) }
    changeLoop(1 | 16, 1 | 16 | 2)
    until("loop off and on, \(live())") { survives(.advance, rate: 0, muted: false) }
    press("tune")
    until("authored volume and time while paused, \(live())") {
      player.volume == 0.5 && player.rate == 0 && abs(player.currentTime().seconds - 2) < 0.1
    }
    press("play")
    until("playback at the authored speed, \(live())") { player.rate == 2 }
    until("playback past the authored time") { player.currentTime().seconds > 2.5 }
    press("play")
    until("a pause that keeps the playhead, \(live())") { player.rate == 0 }
    let pausedAt = player.currentTime().seconds
    press("loop")
    until("loop change after playback advanced to \(pausedAt), \(live())") {
      player.actionAtItemEnd == .pause && player.currentItem?.status == .readyToPlay
        && abs(player.currentTime().seconds - pausedAt) < 0.05
    }
    press("untime")
    let settled = Date().addingTimeInterval(0.2)
    until("the main loop") { Date() > settled }
    guard player.currentTime().seconds > 2.5 else {
      fatalError("an unchanged or cleared currentTime moved the playhead, \(live())")
    }
    press("play")
    until("playback again, \(live())") { player.rate == 2 }
    press("tune")
    until("a new speed during playback, \(live())") { player.rate == 3 && player.volume == 0.25 }

    // A retiring session releases a transport that is still showing.
    press("toggle")
    until("transport at shutdown") { transport(bound) != nil }
    let last = transport(bound)!
    host.teardownForTermination()
    guard last.player == nil, last.superview == nil, bound.controls == nil,
      player.currentItem == nil
    else { fatalError("retired session kept its transport") }
    print("Checked video controls shown, blocked, bound, looped, recycled, removed and shut down")
  }
}
