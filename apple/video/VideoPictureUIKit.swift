import AVKit
import UIKit

typealias PictureControls = AVPlayerViewController

func entryPresentedStack(_ entry: ExactSceneEntry) -> UInt32 { entry.presented_stack }
func entryBackWithheld(_ entry: ExactSceneEntry) -> Bool { entry.backGuarded }

extension VideoPicture {
  /// The system floats a video only in a session for playback.
  func preparePlayback() {
    let session = AVAudioSession.sharedInstance()
    guard session.category != .playback, session.category != .playAndRecord else { return }
    try? session.setCategory(.playback, options: .mixWithOthers)
  }
}

extension SceneVideoView {
  func playerViewControllerWillStartPictureInPicture(_ controller: AVPlayerViewController) {
    VideoPicture.of(self)?.willOpen(controller)
  }

  func playerViewControllerDidStartPictureInPicture(_: AVPlayerViewController) {
    VideoPicture.of(self)?.opened()
  }

  func playerViewControllerDidStopPictureInPicture(_ controller: AVPlayerViewController) {
    VideoPicture.of(self)?.closed(controller)
  }

  func playerViewController(
    _ controller: AVPlayerViewController, failedToStartPictureInPictureWithError _: Error
  ) { VideoPicture.of(self)?.failed(controller) }

  func playerViewController(
    _: AVPlayerViewController,
    restoreUserInterfaceForPictureInPictureStopWithCompletionHandler done: @escaping (Bool) -> Void
  ) { VideoPicture.of(self)?.restore(done) ?? done(false) }
}

@MainActor func videoFloats(_ view: SceneVideoView) -> Bool {
  VideoPicture.of(view)?.isOpen == true
}

@MainActor func adoptPicture(_ view: SceneVideoView, _ controls: AVPlayerViewController) {
  _ = VideoPicture.of(view)?.adopt(controls)
}

extension SceneVideoView {
  func pictureMoved(_: SessionView?) { updateVideoLayout() }

  func pictureOpened() { updatePlayback() }

  func pictureClosed(retired: Bool) {
    if retired { return stop() }
    if player?.rate == 0 { waitsForPlay = true }
    updatePlayback()
  }
}

extension SessionView {
  func readyPicture(_ view: SceneVideoView, _ id: UInt32, _ flags: UInt32) {
    VideoPicture.attach(view, self, id, flags) {
      [weak self, weak view] event, name in
      DispatchQueue.main.async {
        guard let self, let view, self.views[id] === view,
          let target = self.snapshot?.nativeTarget(id)
        else { return }
        self.nativeInput(target, event, value: name)
      }
    }
  }

  func keepsPicture(_ view: SceneVideoView) -> Bool {
    VideoPicture.of(view)?.outlivesPage() == true
  }

  func detachPicture(_ view: SceneVideoView) { VideoPicture.detach(view) }

  func floatVideo(_ id: UInt32?) { VideoPicture.apply(self, id) }

  /// The system has already brought the app back.
  func showForPicture() {}
}
