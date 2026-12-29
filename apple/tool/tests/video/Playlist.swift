import AVKit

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
  let inline = current.preferredMaximumResolution
  let screen = CGSize(width: 1920 / scale, height: 1080 / scale)
  #if os(iOS)
    let controller = stream.controls as! AVPlayerViewController
    controller.view.layoutIfNeeded()
    let overlay = controller.contentOverlayView!
    let original = overlay.bounds
    overlay.bounds.size = screen
    overlay.layoutIfNeeded()
    precondition(current.preferredMaximumResolution == CGSize(width: 1920, height: 1080))
    overlay.bounds = original
    overlay.layoutIfNeeded()
  #else
    let face = stream.controls as! AVPlayerView
    let original = face.frame
    face.setFrameSize(screen)
    face.delegate!.playerViewDidEnterFullScreen!(face)
    precondition(current.preferredMaximumResolution == CGSize(width: 1920, height: 1080))
    face.frame = original
    face.delegate!.playerViewDidExitFullScreen!(face)
  #endif
  precondition(current.preferredMaximumResolution == inline)
  stream.configure(source: "PLAYLIST_BASE/loop/master.m3u8", flags: 7, fit: 2, label: "")
  let queue = stream.player!
  let until = Date().addingTimeInterval(10)
  while queue.items().count < 2 || queue.currentItem?.presentationSize != film {
    precondition(Date() < until, "waiting for the next loop")
    RunLoop.main.run(until: Date().addingTimeInterval(0.01))
  }
  stream.frame.size = screen
  stream.updateVideoLayout()
  for copy in queue.items() {
    precondition(copy.preferredMaximumResolution == CGSize(width: 1920, height: 1080))
  }
  stream.removeFromSuperview()
}
