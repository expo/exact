import AVKit
import UIKit

extension SceneVideoView: AVPlayerViewControllerDelegate {
  func playerViewController(
    _ controller: AVPlayerViewController,
    willBeginFullScreenPresentationWithAnimationCoordinator coordinator:
      UIViewControllerTransitionCoordinator
  ) {
    guard controller === controls else { return }
    fullScreen = true
    coordinator.animate(alongsideTransition: nil) { [weak self] context in
      if context.isCancelled, controller === self?.controls { self?.fullScreen = false }
    }
  }

  func playerViewController(
    _ controller: AVPlayerViewController,
    willEndFullScreenPresentationWithAnimationCoordinator coordinator:
      UIViewControllerTransitionCoordinator
  ) {
    guard controller === controls else { return }
    if !coordinator.animate(
      alongsideTransition: nil,
      completion: { [weak self] context in
        if !context.isCancelled, controller === self?.controls { self?.fullScreen = false }
      })
    {
      fullScreen = false
    }
  }
}

/// Keep one queue, current item and playhead across changes to `controls` and `object-fit`.
@MainActor
func presentVideoControls(
  _ host: SceneVideoView, _ current: UIViewController?, _ player: AVPlayer?,
  _ picture: AVPlayerLayer
) -> UIViewController? {
  var owner: UIResponder? = host.next
  while let responder = owner, !(responder is UIViewController) { owner = responder.next }
  let existing = current as? AVPlayerViewController
  guard let player, let parent = owner as? UIViewController else {
    if let existing {
      host.fullScreen = false
      existing.willMove(toParent: nil)
      existing.player = nil
      existing.view.removeFromSuperview()
      existing.removeFromParent()
    }
    return nil
  }

  let controller = existing ?? AVPlayerViewController()
  if controller.updatesNowPlayingInfoCenter { controller.updatesNowPlayingInfoCenter = false }
  if existing == nil {
    controller.delegate = host
    adoptPicture(host, controller)
  }
  // Attaching another video output before the first seek can reset a paused
  // item to time zero. Preserve only that jump, leaving normal playback alone.
  let layered = picture.frame != host.bounds || pictureNeedsLayer(host)
  let attaching = controller.player !== player || (layered && picture.player !== player)
  let pausedAt = attaching && player.timeControlStatus == .paused ? player.currentTime() : .invalid
  let moving = controller.parent !== parent
  if moving {
    if controller.parent != nil {
      controller.willMove(toParent: nil)
      controller.view.removeFromSuperview()
      controller.removeFromParent()
    }
    parent.addChild(controller)
  }
  if controller.videoGravity != picture.videoGravity {
    controller.videoGravity = picture.videoGravity
  }
  if controller.player !== player { controller.player = player }
  if controller.view.frame != host.bounds { controller.view.frame = host.bounds }
  if moving {
    host.addSubview(controller.view)
    controller.didMove(toParent: parent)
  }

  // Intrinsic sizing can put the picture outside the box. Keep the transport bar
  // inside it by positioning only the picture below AVKit's controls.
  if layered, let overlay = controller.contentOverlayView {
    overlay.clipsToBounds = true
    overlay.backgroundColor = .black
    if picture.superlayer !== overlay.layer { overlay.layer.addSublayer(picture) }
    if picture.player !== player { picture.player = player }
  } else {
    picture.player = nil
    picture.removeFromSuperlayer()
    controller.contentOverlayView?.backgroundColor = nil
  }
  if pausedAt.isNumeric, pausedAt > .zero, player.currentTime() == .zero {
    player.seek(to: pausedAt, toleranceBefore: .zero, toleranceAfter: .zero)
  }
  return controller
}

// VideoPicture.swift replaces these in an app that can float a video.
@MainActor private func adoptPicture<T: UIView>(_: T, _ controls: AVPlayerViewController) {
  controls.allowsPictureInPicturePlayback = false
}
@MainActor private func pictureNeedsLayer<T: UIView>(_: T) -> Bool { false }
