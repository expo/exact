extension SceneVideoView {
  fileprivate func checkVideo() {
    func set(_ flags: UInt32, volume: Float = 1) {
      configure(source: "clip.mp4", flags: flags | 16, fit: 0, label: "", volume: volume)
    }
    set(64)
    guard let player else { fatalError("no video") }
    precondition(player.audiovisualBackgroundPlaybackPolicy == .continuesIfPossible)
    set(0)
    precondition(self.player === player && player.audiovisualBackgroundPlaybackPolicy == .pauses)
    set(64 | 4)
    precondition(player.audiovisualBackgroundPlaybackPolicy == .pauses)
    set(64, volume: 0)
    precondition(player.audiovisualBackgroundPlaybackPolicy == .pauses)
    set(64)
    precondition(player.audiovisualBackgroundPlaybackPolicy == .continuesIfPossible)
    player.pause()
    NotificationCenter.default.post(
      name: UIApplication.willEnterForegroundNotification, object: nil)
    precondition(player.rate == 0)
    resetRecycledVideo()
    set(1)
    precondition(self.player?.audiovisualBackgroundPlaybackPolicy == .pauses)
    precondition(player.currentItem == nil && player.rate == 0)
  }
}

extension SceneAudioView {
  fileprivate func checkAudio() {
    let home = Notification(name: UIScene.didEnterBackgroundNotification)
    func set(_ flags: UInt32, volume: Float = 1) {
      configure(source: "clip.mp4", flags: flags, volume: volume, rate: 1)
    }
    resume()
    set(0)
    guard let player else { fatalError("no audio") }
    suspend(home)
    precondition(player.rate == 1)
    player.pause()
    resume()
    precondition(player.rate == 0)
    for (flags, volume) in [(UInt32(1), Float(1)), (4, 1), (0, 0)] {
      set(1)
      set(flags, volume: volume)
      suspend(home)
      precondition(player.rate == 0)
      resume()
    }
    set(0)
    suspend(home)
    precondition(player.rate == 1)
    set(4)
    precondition(player.rate == 0)
    resume()
    set(1)
    set(0)
    suspend(Notification(name: UIScene.didDisconnectNotification))
    precondition(player.rate == 0)
    stop()
    resume()
    precondition(player.currentItem == nil && player.rate == 0)
  }
}

@main
struct BackgroundPlayback {
  @MainActor static func main() throws {
    let assets = Bundle.main.bundleURL.appendingPathComponent("assets")
    try FileManager.default.createDirectory(at: assets, withIntermediateDirectories: true)
    try Data(CLIP_BYTES).write(to: assets.appendingPathComponent("clip.mp4"))
    SceneVideoView(frame: .zero).checkVideo()
    let audio = SceneAudioView()
    audio.checkAudio()
    print("background playback passed")
  }
}
