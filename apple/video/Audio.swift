import AVFoundation
import UIKit

/// A hidden media leaf owns playback for one mounted generation.
final class SceneAudioView: UIView {
  let audio = AudioPlayer()

  override init(frame: CGRect) {
    super.init(frame: frame)
    if MediaPlayback.background { audio.activate = Self.activate }
  }

  @available(*, unavailable)
  required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

  override func didMoveToWindow() {
    super.didMoveToWindow()
    let center = NotificationCenter.default
    center.removeObserver(self)
    guard let window else { return suspend() }
    if let scene = window.windowScene {
      center.addObserver(
        self, selector: #selector(suspend), name: UIScene.didEnterBackgroundNotification,
        object: scene)
      center.addObserver(
        self, selector: #selector(suspend), name: UIScene.didDisconnectNotification, object: scene)
      center.addObserver(
        self, selector: #selector(resume), name: UIScene.willEnterForegroundNotification,
        object: scene)
      if scene.activationState == .background || scene.activationState == .unattached {
        return suspend()
      }
    } else {
      center.addObserver(
        self, selector: #selector(suspend), name: UIApplication.didEnterBackgroundNotification,
        object: nil)
      center.addObserver(
        self, selector: #selector(resume), name: UIApplication.willEnterForegroundNotification,
        object: nil)
      if UIApplication.shared.applicationState == .background { return suspend() }
    }
    resume()
  }

  @objc func suspend(_ notification: Notification? = nil) {
    audio.suspend(
      playingOn: MediaPlayback.background
        && (notification?.name == UIScene.didEnterBackgroundNotification
          || notification?.name == UIApplication.didEnterBackgroundNotification)
    )
  }

  @objc func resume(_ notification: Notification? = nil) { audio.resume() }

  func stop() { audio.stop() }

  private static func activate() {
    let session = AVAudioSession.sharedInstance()
    do {
      try session.setCategory(.playback, options: MediaPlayback.mix ? [.mixWithOthers] : [])
      try session.setActive(true)
    } catch {
      NSLog("Could not configure audio playback: %@", error.localizedDescription)
    }
  }
}

extension SessionView {
  func audioType(_ id: UInt32) -> UIView.Type? {
    let audio: ExactSceneAudioPlayback? = snapshot?.row(id, .audioplayback)
    return audio == nil ? nil : SceneAudioView.self
  }

  func syncAudio(_ id: UInt32) {
    guard let view = views[id] as? SceneAudioView else { return }
    guard let snapshot, let audio: ExactSceneAudioPlayback = snapshot.row(id, .audioplayback),
      let media: ExactSceneVideoMedia = snapshot.row(id, .videomedia)
    else { return view.stop() }
    let source = stringBytes {
      exact_snapshot_side_text(snapshot.raw, SceneTable.videomedia.rawValue, UInt64(id), $0)
    }
    if MediaPlayback.audioReports {
      view.audio.report = { [weak self, weak view] event, seconds, source in
        guard let self, let view, self.views[id] === view,
          let target = self.snapshot?.nativeTarget(id)
        else { return }
        self.nativeInput(target, event, request: seconds.bitPattern, value: source)
      }
    }
    view.audio.configure(
      source: source, flags: media.flags, volume: audio.volume, rate: audio.rate,
      position: media.position)
  }

  /// The node of the audio, then the second as two halves.
  func seekAudio(_ batch: ArraySlice<(UInt32, UInt32)>) {
    let words = batch.map(\.1)
    guard words.count == 3, let view = views[words[0]] as? SceneAudioView else { return }
    view.audio.seek(to: Double(bitPattern: UInt64(words[1]) | UInt64(words[2]) << 32))
  }
}
