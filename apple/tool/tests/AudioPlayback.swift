extension AudioPlayer {
  fileprivate func checkPlayback(_ bundle: URL) throws {
    let bundled = "app:/assets/quiet.wav"
    let file = bundle.appendingPathComponent("assets/quiet.wav")
    try silence(seconds: 0.25, at: file)
    precondition(Self.url(bundled, bundle: bundle) == file.resolvingSymlinksInPath())
    precondition(Self.url("app:/../quiet.wav", bundle: bundle) == nil)
    // A bundled file with the same name never stands in for a file that the app keeps.
    let folder = URL(fileURLWithPath: NSHomeDirectory()).appendingPathComponent("tmp")
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    let kept = folder.appendingPathComponent("\(UUID().uuidString).wav")
    defer { try? FileManager.default.removeItem(at: kept) }
    try FileManager.default.copyItem(at: file, to: kept)
    let duplicate = bundle.appendingPathComponent("assets/tmp")
    try FileManager.default.createDirectory(at: duplicate, withIntermediateDirectories: true)
    precondition(Self.url("app:/assets/tmp/../quiet.wav", bundle: bundle) == nil)
    try FileManager.default.copyItem(
      at: file, to: duplicate.appendingPathComponent(kept.lastPathComponent))
    let source = "app:/tmp/\(kept.lastPathComponent)"
    precondition(Self.url(source, bundle: bundle) == kept.resolvingSymlinksInPath())
    // The second name starts with a combining mark, which joins the slash in a character.
    let missing = "\(UUID().uuidString).wav"
    for gone in [missing, "\u{301}\(missing)"] {
      try FileManager.default.copyItem(at: file, to: duplicate.appendingPathComponent(gone))
      precondition(
        Self.url("app:/tmp/\(gone)", bundle: bundle) == nil,
        "a bundled file played for a missing one")
    }
    precondition(Self.url("app:/tmp/../\(kept.lastPathComponent)", bundle: bundle) == nil)
    precondition(Self.url("https://example.org/song.mp3")?.scheme == "https")
    resume()
    configure(source: source, flags: 7, volume: 0.4, rate: 1.5, bundle: bundle)
    guard let player, let item = player.currentItem else { fatalError("no player") }
    precondition(player.rate == 0 && player.volume == 0.4 && player.isMuted)
    @MainActor final class Counter { var ends = 0 }
    let counter = Counter()
    let center = NotificationCenter.default
    let observer = center.addObserver(
      forName: AVPlayerItem.didPlayToEndTimeNotification, object: item, queue: .main
    ) { _ in MainActor.assumeIsolated { counter.ends += 1 } }
    defer { center.removeObserver(observer) }
    configure(source: source, flags: 6, volume: 0.4, rate: 1.5)
    func waitForEnds(_ count: Int) {
      let deadline = Date(timeIntervalSinceNow: 10)
      while counter.ends < count {
        precondition(Date() < deadline, "expected \(count) completions, got \(counter.ends)")
        RunLoop.main.run(mode: .default, before: deadline)
      }
    }
    waitForEnds(2)
    suspend(playingOn: false)
    precondition(player.rate == 0)
    resume()
    precondition(player.rate == 1.5)
    configure(source: source, flags: 1, volume: 0.7, rate: 1)
    precondition(player.rate == 0 && !player.isMuted && player.volume == 0.7)
    configure(source: source, flags: 0, volume: 1, rate: 1)
    waitForEnds(3)
    suspend(playingOn: false)
    resume()
    precondition(player.rate == 0, "foregrounding restarted a finished track")
    configure(source: source, flags: 1, volume: 1, rate: 1)
    configure(source: source, flags: 0, volume: 1, rate: 1)
    waitForEnds(4)
    configure(source: "", flags: 1, volume: 1, rate: 1)
    precondition(player.currentItem == nil && player.rate == 0)
    configure(source: bundled, flags: 6, volume: 1, rate: 1, bundle: bundle)
    guard let replacement = self.player, replacement !== player else {
      fatalError("no replacement")
    }
    stop()
    center.post(name: AVPlayerItem.didPlayToEndTimeNotification, object: item)
    resume()
    precondition(
      self.player == nil && replacement.currentItem == nil && replacement.rate == 0
        && self.center.isEmpty)
  }

  /// `AVPlayer.pause` stands for headphones that come off, a call or another app.
  fileprivate func checkSystemPause(_ bundle: URL) throws {
    try silence(seconds: 120, at: bundle.appendingPathComponent("assets/chapter.wav"))
    try silence(seconds: 1, at: bundle.appendingPathComponent("assets/short.wav"))
    var events: [(SceneNativeEvent, String)] = []
    report = { events.append(($0, $1)) }
    var (source, rate) = ("assets/chapter.wav", Float(1))
    func set(_ flags: UInt32) {
      configure(source: source, flags: flags, volume: 0.5, rate: rate, bundle: bundle)
    }
    func settle() { RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.3)) }
    func expect(_ expected: [SceneNativeEvent], _ reason: String) {
      let deadline = Date(timeIntervalSinceNow: 10)
      while events.count < expected.count && Date() < deadline {
        RunLoop.main.run(mode: .default, before: Date(timeIntervalSinceNow: 0.02))
      }
      settle()
      precondition(events.map(\.0) == expected, "\(reason): \(events)")
      precondition(events.allSatisfy { $0.1 == source })
      events = []
    }
    resume()
    set(0)
    expect([.play], "Play")
    for change in ["foreground", "rate"] {
      player!.pause()
      expect([.pause], "a system pause")
      if change == "foreground" {
        suspend(playingOn: false)
        resume()
      } else {
        rate = 1.5
        set(0)
      }
      expect([], "the hold")
      precondition(player!.rate == 0, "\(change) started a player that the system paused")
      set(1)
      expect([], "a stop that was reported")
      set(0)
      expect([.play], "Play after a system pause")
      precondition(player!.rate == rate)
    }
    // A stop that the app has not heard of yet holds too.
    player!.pause()
    suspend(playingOn: false)
    resume()
    expect([.pause], "a system pause on the way to the background")
    precondition(player!.rate == 0)
    set(1)
    set(0)
    expect([.play], "Play")

    suspend(playingOn: false)
    settle()
    resume()
    expect([], "a visit to the background")
    precondition(player!.rate == rate)
    set(1)
    expect([.pause], "Pause")
    set(0)
    expect([.play], "Play")

    player!.pause()
    expect([.pause], "a system pause")
    source = "assets/short.wav"
    set(0)
    expect([], "another source")
    precondition(player!.rate == 0, "a new source started after a system pause")
    source = "assets/chapter.wav"
    set(1)
    set(0)
    expect([.play], "Play")
    player!.pause()
    source = "assets/short.wav"
    set(0)
    expect([.play, .ended], "another source")
    set(1)
    set(2)
    expect([.play], "a loop")
    settle()
    settle()
    expect([], "a loop")
    source = "assets/none.wav"
    set(0)
    expect([.mediaerror], "a missing file")
    try Data("no sound".utf8).write(to: bundle.appendingPathComponent("assets/broken.wav"))
    source = "assets/broken.wav"
    set(0)
    expect([.mediaerror], "a file without sound")
    stop()
  }
}

private func silence(seconds: Double, at file: URL) throws {
  let format = AVAudioFormat(standardFormatWithSampleRate: 8000, channels: 1)!
  let frames = AVAudioFrameCount(8000 * seconds)
  let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: frames)!
  buffer.frameLength = buffer.frameCapacity
  buffer.floatChannelData![0].initialize(repeating: 0, count: Int(buffer.frameLength))
  let output = AVAudioFormat(
    commonFormat: .pcmFormatInt16, sampleRate: 8000, channels: 1, interleaved: true)!
  try AVAudioFile(forWriting: file, settings: output.settings).write(from: buffer)
}

@main
struct AudioPlayback {
  @MainActor static func main() throws {
    let files = FileManager.default
    let bundle = files.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try files.createDirectory(
      at: bundle.appendingPathComponent("assets"), withIntermediateDirectories: true)
    defer { try? files.removeItem(at: bundle) }
    weak var retired: SceneAudioView?
    try autoreleasepool {
      let view = SceneAudioView()
      retired = view
      try view.audio.checkPlayback(bundle)
      try view.audio.checkSystemPause(bundle)
    }
    precondition(retired == nil)
    print("audio playback passed")
  }
}
