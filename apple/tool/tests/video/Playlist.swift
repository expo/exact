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
  precondition(
    videoResolution(box: film, scale: 2, fit: 5, picture: box)
      == CGSize(width: 200, height: 300))

  stream.frame.size = CGSize(width: 200 / scale, height: 300 / scale)
  stream.configure(source: "PLAYLIST_BASE/small/master.m3u8", flags: 4, fit: 2, label: "")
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
  func play(_ name: String) {
    stream.configure(source: "PLAYLIST_BASE/\(name)/master.m3u8", flags: 4, fit: 2, label: "")
    let next = stream.player!
    let current = next.currentItem!
    let until = Date().addingTimeInterval(10)
    while !(next.currentTime().seconds > 0 && current.presentationSize.width > 0) {
      precondition(
        Date() < until && current.error == nil,
        "waiting for \(name), \(String(describing: current.error))")
      RunLoop.main.run(until: Date().addingTimeInterval(0.01))
    }
    precondition(!current.startsOnFirstEligibleVariant)
    precondition((current.asset as? AVURLAsset)?.url.scheme == "http")
  }
  play("large")
  stream.frame.size = CGSize(width: 200 / scale, height: 300 / scale)
  play("encrypted")
  // Drive the same geometry and delegate callbacks as the system transport.
  stream.configure(source: "PLAYLIST_BASE/encrypted/master.m3u8", flags: 37, fit: 2, label: "")
  let current = stream.player!.currentItem!
  let ready = Date().addingTimeInterval(10)
  while current.presentationSize != film {
    precondition(Date() < ready, "waiting for inline dimensions")
    RunLoop.main.run(until: Date().addingTimeInterval(0.05))
  }
  let inline = current.preferredMaximumResolution
  let screen = CGSize(width: 1920 / scale, height: 1080 / scale)
  func checkScreen(_ enter: () -> Void) {
    for mode: UInt32 in [4, 5] {
      stream.configure(
        source: "PLAYLIST_BASE/encrypted/master.m3u8", flags: 37, fit: mode, label: "")
      enter()
      precondition(
        current.preferredMaximumResolution == CGSize(width: 1920, height: 1080),
        "full screen fit \(mode)")
    }
    stream.configure(source: "PLAYLIST_BASE/encrypted/master.m3u8", flags: 37, fit: 2, label: "")
  }
  #if os(iOS)
    let controller = stream.controls as! AVPlayerViewController
    controller.view.layoutIfNeeded()
    let overlay = controller.contentOverlayView!
    let original = overlay.bounds
    checkScreen {
      overlay.bounds.size = screen
      overlay.layoutIfNeeded()
    }
    if #available(iOS 17, *) {
      let viewport = stream.fullScreenPicture!
      viewport.traitOverrides.displayScale = 2 * scale
      viewport.updateTraitsIfNeeded()
      precondition(current.preferredMaximumResolution == CGSize(width: 3840, height: 2160))
      viewport.traitOverrides.remove(UITraitDisplayScale.self)
      viewport.updateTraitsIfNeeded()
    }
    overlay.bounds.size = .zero
    overlay.layoutIfNeeded()
    precondition(current.preferredMaximumResolution == .zero)
    overlay.bounds = original
    overlay.layoutIfNeeded()
  #else
    let face = stream.controls as! AVPlayerView
    let original = face.frame
    checkScreen {
      face.setFrameSize(screen)
      face.delegate!.playerViewDidEnterFullScreen!(face)
    }
    face.setFrameSize(.zero)
    stream.updateResolution()
    precondition(current.preferredMaximumResolution == .zero)
    face.frame = original
    face.delegate!.playerViewDidExitFullScreen!(face)
  #endif
  precondition(current.preferredMaximumResolution == inline)
  #if os(iOS)
    if #available(iOS 17, *) {
      let bounds = stream.bounds
      stream.traitOverrides.displayScale = 2 * scale
      stream.updateTraitsIfNeeded()
      precondition(
        stream.bounds == bounds
          && current.preferredMaximumResolution == CGSize(width: 400, height: 225))
      stream.traitOverrides.remove(UITraitDisplayScale.self)
      stream.updateTraitsIfNeeded()
      precondition(current.preferredMaximumResolution == inline)
    }
  #endif
  stream.configure(source: "PLAYLIST_BASE/loop/master.m3u8", flags: 7, fit: 2, label: "")
  let queue = stream.player!
  let until = Date().addingTimeInterval(10)
  while queue.items().count < 2 || queue.currentItem?.presentationSize != film {
    precondition(Date() < until, "waiting for the next loop")
    RunLoop.main.run(until: Date().addingTimeInterval(0.01))
  }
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
  stream.removeFromSuperview()
}
