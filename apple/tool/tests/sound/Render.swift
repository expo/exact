// Renders the player without a device, in slices of 5 ms, and reads what it drew.
import AVFAudio
import Foundation

#if os(iOS)
  import AVFoundation
  import UIKit
  let soundSession = (playback: true, mixes: !CommandLine.arguments.contains("exclusive"))
#endif

final class Clock: @unchecked Sendable {
  var now = 0.0
  var starts = 0
  /// How long after it is rendered a slice is heard.
  var latency = 0.0
  var refuses = false
}

// Shadows Darwin's clock on a device that slept for an hour.
func clock_gettime_nsec_np(_ id: clockid_t) -> UInt64 {
  DispatchTime.now().uptimeNanoseconds + (id == CLOCK_MONOTONIC_RAW ? 3_600_000_000_000 : 0)
}

@main
struct Render {
  static let rate = 48000.0
  static let frames: AVAudioFrameCount = 240

  static func wav(_ name: String, _ seconds: Double, in dir: URL, _ wave: (Double) -> Double)
    throws
  {
    let format = AVAudioFormat(standardFormatWithSampleRate: rate, channels: 1)!
    let count = Int(rate * seconds)
    let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: AVAudioFrameCount(count))!
    buffer.frameLength = AVAudioFrameCount(count)
    for i in 0..<count { buffer.floatChannelData![0][i] = Float(wave(Double(i) / rate)) }
    let settings: [String: Any] = [
      AVFormatIDKey: kAudioFormatLinearPCM, AVSampleRateKey: rate, AVNumberOfChannelsKey: 1,
      AVLinearPCMBitDepthKey: 16, AVLinearPCMIsFloatKey: false,
    ]
    let file = try AVAudioFile(forWriting: dir.appendingPathComponent(name), settings: settings)
    try file.write(from: buffer)
  }

  static func main() throws {
    #if os(iOS)
      for (name, allowed) in [
        ("playback", true), ("playback-mix", true), ("ambient", false), ("unknown", false),
      ] {
        let playback = bundledSoundSession(name).playback
        precondition(sequenceBackgroundAudio(playback: playback, modes: ["audio"]) == allowed)
        precondition(!sequenceBackgroundAudio(playback: playback, modes: nil))
        precondition(!sequenceBackgroundAudio(playback: playback, modes: ["fetch"]))
      }
    #endif
    let dir = URL(fileURLWithPath: CommandLine.arguments[1])
    try wav("click.wav", 0.02, in: dir) { _ in 0.5 }
    try wav("hum.wav", 2, in: dir) { 0.5 * sin(2 * .pi * 500 * $0) }
    try wav("loop.wav", 0.1, in: dir) { 0.5 * sin(2 * .pi * 500 * $0) }

    let clock = Clock()
    var device = SoundDevice()
    let rendered = device.heard(AVAudioTime(hostTime: mach_absolute_time()))
    guard let rendered, abs(rendered - device.now()) < 1000 else {
      fatalError("a slice is heard \(String(describing: rendered)) on a clock of \(device.now())")
    }
    device.now = { clock.now }
    device.finished = .dataRendered
    device.slice = { _ in 5 }
    // Without a device a node's time is where the next slice begins.
    device.heard = { _ in clock.now + clock.latency }
    @Sendable func startOffline(_ engine: AVAudioEngine) throws {
      let format = AVAudioFormat(standardFormatWithSampleRate: rate, channels: 2)!
      if !engine.isInManualRenderingMode {
        try engine.enableManualRenderingMode(.offline, format: format, maximumFrameCount: frames)
      }
      try engine.start()
    }
    device.start = { engine in
      clock.starts += 1
      if clock.refuses { throw CocoaError(.featureUnsupported) }
      try startOffline(engine)
    }
    let decode = DispatchSemaphore(value: 0)
    let player = SoundPlayer(device: device) { name in
      if name == "waiting.wav" {
        guard decode.wait(timeout: .now() + 10) == .success else { return nil }
        return dir.appendingPathComponent("click.wav")
      }
      return dir.appendingPathComponent(name)
    }

    var left: [Float] = []
    var right: [Float] = []
    func render(_ milliseconds: Int) throws {
      for _ in 0..<milliseconds / 5 {
        player.send([])
        try player.queue.sync {
          var drawn = [[Float]](repeating: [Float](repeating: 0, count: Int(frames)), count: 2)
          if let engine = player.engine, engine.isRunning {
            let out = AVAudioPCMBuffer(
              pcmFormat: engine.manualRenderingFormat, frameCapacity: frames)!
            guard try engine.renderOffline(frames, to: out) == .success else {
              fatalError("the engine rendered no slice")
            }
            for channel in 0..<2 {
              drawn[channel] = Array(
                UnsafeBufferPointer(start: out.floatChannelData![channel], count: Int(frames)))
            }
          }
          left += drawn[0]
          right += drawn[1]
          clock.now += 5
        }
      }
    }
    func onsets(from start: Int) -> [Double] {
      var found: [Double] = []
      var quiet = 1000
      for i in start..<left.count {
        if abs(left[i]) > 0.05 {
          if quiet > 200 { found.append(Double(i - start) / rate * 1000) }
          quiet = 0
        } else {
          quiet += 1
        }
      }
      return found
    }
    /// Upward zero crossings on the right in the last 40 ms.
    func cycles() -> Int {
      let tail = right.suffix(40 * 48)
      return zip(tail, tail.dropFirst()).filter { $0 <= 0 && $1 > 0 }.count
    }
    /// The largest step from a sample to the next on the left.
    func jump(from start: Int) -> Float {
      zip(left[start...], left[(start + 1)...]).map { abs($0 - $1) }.max()!
    }
    func sounds() -> Bool { left.suffix(480).contains { $0 > 0.3 } }
    func check(_ passed: Bool, _ what: String) {
      guard !passed else { return }
      print("FAILED:", what)
      exit(1)
    }

    let even = SIMD3(1.0, 1, 0)
    player.prepare(["click.wav", "hum.wav", "loop.wav"])
    // A hit asked for before its file is decoded waits for the file.
    player.send([.play(id: 1, src: "click.wav", at: 0, values: even)])
    let limit = Date() + 30
    while player.queue.sync(execute: { player.engine?.isRunning != true }) && Date() < limit {
      usleep(1000)
    }
    try render(100)
    check(onsets(from: 0).count == 1, "the first hit plays once its file is decoded")
    // The middle of the 20 ms click, at 0.5 from a mono file, comes 3 dB lower on each side.
    if let first = left.firstIndex(where: { $0 > 0.05 }) {
      check(abs(left[first + 480] - 0.354) < 0.01, "the centre plays at \(left[first + 480])")
    }

    let base = clock.now
    var start = left.count
    player.send(
      (0..<3).map {
        .play(
          id: UInt64(10 + $0), src: "click.wav", at: base + 100 + Double($0) * 125,
          values: SIMD3(1, [1, 2, 0.5][$0], 0))
      })
    try render(500)
    let hits = onsets(from: start)
    print("hits", hits)
    check(hits.count == 3, "three hits, got \(hits)")
    for (hit, due) in zip(hits, [100.0, 225, 350]) {
      check(abs(hit - due) < 0.5, "a hit due at \(due) ms started at \(hit) ms")
    }

    // A waiting hit keeps its time and gain while its rate changes.
    start = left.count
    player.send([.play(id: 18, src: "click.wav", at: clock.now + 60, values: even)])
    for i in 1...10 {
      player.send([.change(id: 18, values: SIMD3(.nan, 1 + Double(i) / 10, .nan), ramp: 0)])
      try render(5)
    }
    try render(50)
    let kept = onsets(from: start)
    check(kept.count == 1 && abs(kept[0] - 60) < 3, "a changed hit due at 60 ms: \(kept)")

    start = left.count
    player.send([.play(id: 19, src: "click.wav", at: clock.now - 101, values: even)])
    try render(50)
    check(onsets(from: start).isEmpty, "a hit more than 100 ms late is dropped")

    player.send([.play(id: 20, src: "hum.wav", at: clock.now, values: even)])
    try render(100)
    let low = cycles()
    player.send([.change(id: 20, values: SIMD3(.nan, 2, 1), ramp: 20)])
    try render(80)
    let high = cycles()
    print("cycles in 40 ms", low, high)
    check(abs(low - 20) <= 1 && abs(high - 40) <= 1, "the pitch doubles")
    let tail = 40 * 48
    check(left.suffix(tail).allSatisfy { abs($0) < 0.001 }, "a right pan leaves the left silent")
    check(right.suffix(tail).contains { $0 > 0.4 }, "a right pan plays on the right")

    // The hum still sounds, and a scheduled hit waits.
    player.send([
      .play(id: 21, src: "click.wav", at: clock.now + 50, values: even),
      .end(id: 20, at: clock.now), .end(id: 21, at: clock.now),
    ])
    // A stop takes effect at the next slices, and the speed unit's filter has a short tail.
    try render(15)
    start = left.count
    try render(200)
    check(
      left[start...].allSatisfy { $0 == 0 } && right[start...].allSatisfy { $0 == 0 },
      "stopping leaves silence")

    // The steepest step of the tone is 0.0232, and 0.0347 at a rate of 1.5.
    player.send([.play(id: 22, src: "loop.wav", at: clock.now, values: even, looped: true)])
    for (rate, steepest) in [(1.0, Float(0.024)), (1.5, 0.036)] {
      player.send([.change(id: 22, values: SIMD3(.nan, rate, .nan), ramp: 0)])
      try render(50)
      start = left.count
      try render(500)
      let step = jump(from: start)
      check(sounds() && step < steepest, "a loop at \(rate) joins its ends with a step of \(step)")
    }
    player.send([.end(id: 22, at: clock.now)])
    try render(15)
    start = left.count
    try render(200)
    check(left[start...].allSatisfy { $0 == 0 }, "a stop ends a loop")

    // An output change ends what sounds. The next hit starts a new engine.
    player.send([.play(id: 30, src: "hum.wav", at: clock.now, values: even)])
    try render(50)
    let old = player.queue.sync { player.engine }
    player.send([.play(id: 32, src: "click.wav", at: clock.now + 200, values: even)])
    try render(50)
    old?.stop()
    start = left.count
    NotificationCenter.default.post(name: .AVAudioEngineConfigurationChange, object: old)
    try render(200)
    let moved = onsets(from: start)
    check(moved.count == 1 && abs(moved[0] - 150) < 0.5, "only the waiting hit plays: \(moved)")
    // This hit is due before the first slice of its new engine is heard.
    clock.latency = 20
    start = left.count
    player.send([.play(id: 31, src: "click.wav", at: clock.now + 10, values: even)])
    try render(50)
    clock.latency = 0
    check(clock.starts == 2, "the next hit starts the engine, \(clock.starts) starts")
    let whole = left[start...].filter { abs($0) > 0.3 }.count
    check(whole > 900, "a hit due before the first slice plays whole, not \(whole) frames")
    player.send([.play(id: 33, src: "loop.wav", at: clock.now, values: even, looped: true)])
    try render(50)
    let lost = player.queue.sync { player.engine }
    lost?.stop()
    NotificationCenter.default.post(name: .AVAudioEngineConfigurationChange, object: lost)
    try render(200)
    check(sounds(), "a loop goes on when the output changes")
    player.send([.end(id: 33, at: clock.now)])

    try render(4000)
    check(player.queue.sync { player.engine?.isRunning == true }, "the engine waits 5 s")
    try render(1500)
    check(player.queue.sync { player.engine?.isRunning == false }, "an idle engine stops")

    clock.starts = 0
    clock.refuses = true
    player.send((40..<44).map { .play(id: $0, src: "click.wav", at: clock.now, values: even) })
    try render(20)
    check(
      clock.starts == 1, "a burst asks once for an output that refuses, not \(clock.starts) times")
    player.send([.play(id: 50, src: "loop.wav", at: clock.now, values: even, looped: true)])
    try render(20)
    clock.refuses = false
    player.send([.play(id: 51, src: "click.wav", at: clock.now, values: even)])
    try render(200)
    check(sounds(), "a loop starts with the next output")
    player.send([.end(id: 50, at: clock.now)])
    try render(5500)

    #if os(iOS)
      let center = NotificationCenter.default
      func interrupt(_ type: AVAudioSession.InterruptionType) {
        center.post(
          name: AVAudioSession.interruptionNotification, object: nil,
          userInfo: [AVAudioSessionInterruptionTypeKey: type.rawValue])
      }
      let session = AVAudioSession.sharedInstance()
      check(
        session.category == .playback
          && session.categoryOptions.contains(.mixWithOthers) == soundSession.mixes,
        "the session follows app.json, not \(session.category.rawValue)")
      func chime(_ id: UInt64) throws -> Int {
        let start = left.count
        player.send([.play(id: id, src: "click.wav", at: clock.now, values: even, ambient: true)])
        try render(100)
        return onsets(from: start).count
      }
      let first = try chime(60)
      check(first == 1 && session.category == .ambient, "an idle player mixes the chime")
      player.send([.play(id: 61, src: "loop.wav", at: clock.now, values: even, looped: true)])
      try render(100)
      check(sounds() && session.category == .playback, "a warm engine raises playback")
      let peak = left.count
      _ = try chime(62)
      check(
        sounds() && session.category == .playback && left[peak...].max()! < 0.4,
        "the chime cannot join or silence an instrument")
      player.send([.end(id: 61, at: clock.now)])
      try render(100)
      let warm = clock.starts
      let last = try chime(63)
      check(
        clock.starts - warm == (soundSession.mixes ? 0 : 1),
        "only an exclusive session stops its engine for deactivation")
      check(last == 1 && session.category == .ambient, "the next chime follows the switch")
      player.send([
        .play(id: 64, src: "loop.wav", at: clock.now, values: even, looped: true, ambient: true)
      ])
      try render(100)
      check(sounds(), "an ambient loop sounds before an instrument starts")
      player.send([.play(id: 65, src: "click.wav", at: clock.now, values: even)])
      try render(100)
      check(!sounds() && session.category == .playback, "the chime ends before playback")
      func hit(_ id: UInt64, _ delay: Double, ambient: Bool = false) -> SoundOperation {
        .play(id: id, src: "click.wav", at: clock.now + delay, values: even, ambient: ambient)
      }
      // Preparation can already have put the second hit on a node.
      for earlierFirst in [false, true] {
        start = left.count
        let early = hit(70, 200, ambient: true)
        let later = hit(71, 400)
        player.send([earlierFirst ? early : later])
        try render(50)
        player.send([earlierFirst ? later : early])
        try render(160)
        let earlyHits = onsets(from: start)
        check(
          earlyHits.count == 1 && abs(earlyHits[0] - 200) < 3 && session.category == .ambient,
          "a chime finishes before the instrument starts: \(earlyHits)")
        try render(290)
        let both = onsets(from: start)
        check(
          both.count == 2 && abs(both[1] - 400) < 3 && session.category == .playback,
          "the instrument keeps its start: \(both)")
      }

      for chimeFirst in [true, false] {
        let delay = chimeFirst ? 0.0 : 100.0
        let pair = [hit(72, delay, ambient: true), hit(73, delay)]
        let before = clock.starts
        start = left.count
        player.send(chimeFirst ? pair : pair.reversed())
        try render(200)
        check(
          clock.starts == before && onsets(from: start).count == 1 && left[start...].max()! < 0.4
            && session.category == .playback, "only the instrument plays at a tie")
      }

      // A chime loses a tie even when only its file has loaded.
      start = left.count
      player.send([
        hit(84, 0, ambient: true),
        .play(id: 85, src: "waiting.wav", at: clock.now, values: even),
      ])
      try render(40)
      check(onsets(from: start).isEmpty, "an instrument waiting for its file wins a tie")
      player.send([.end(id: 85, at: clock.now)])

      // Both chimes wait for the same file. Only the first falls inside the instrument.
      start = left.count
      func waiting(_ id: UInt64, _ delay: Double) -> SoundOperation {
        .play(id: id, src: "waiting.wav", at: clock.now + delay, values: even, ambient: true)
      }
      player.send([
        waiting(74, 10), waiting(75, 200), hit(76, 0), .end(id: 76, at: clock.now + 40),
      ])
      try render(60)
      decode.signal()
      func waitForFile(_ src: String, in player: SoundPlayer) {
        let limit = Date() + 10
        while player.queue.sync(execute: { !player.readyToPlay(src) }) && Date() < limit {
          usleep(1000)
        }
        check(player.queue.sync { player.readyToPlay(src) }, "decoded \(src)")
      }
      waitForFile("waiting.wav", in: player)
      try render(240)
      let delayed = onsets(from: start)
      check(
        delayed.count == 2 && abs(delayed[1] - 200) < 3,
        "only the later chime survives a late decode: \(delayed)")

      player.send([hit(83, 0)])
      try render(100)
      var peerDevice = device
      let peerTime = clock.now
      peerDevice.now = { peerTime }
      peerDevice.start = startOffline
      let peer = SoundPlayer(device: peerDevice) { dir.appendingPathComponent($0) }
      peer.send([.play(id: 1, src: "loop.wav", at: clock.now, values: even, looped: true)])
      waitForFile("loop.wav", in: peer)
      check(peer.queue.sync { peer.engine?.isRunning == true }, "another player opened")
      let together = try chime(81)
      check(together == 0 && session.category == .playback, "another player holds playback")
      peer.close()
      peer.queue.sync {}
      let alone = try chime(82)
      check(alone == 1 && session.category == .ambient, "the other player released playback")

      try wav("chapter.wav", 2, in: dir) { _ in 0 }
      // A playing video or chapter can take the exact settings of a short sound.
      for file in ["clip.mp4", "chapter.wav"] {
        player.send([hit(79, 0)])
        try render(100)
        let item = AVPlayerItem(url: dir.appendingPathComponent(file))
        let medium = AVQueuePlayer()
        let repeated = AVPlayerLooper(player: medium, templateItem: item)
        if file == "clip.mp4" {
          try session.setCategory(.playback, options: soundSession.mixes ? .mixWithOthers : [])
          try session.setActive(true)
        } else {
          try activateSoundSession(longForm: true)
        }
        medium.play()
        let until = Date() + 10
        while medium.timeControlStatus != .playing && Date() < until {
          _ = RunLoop.main.run(mode: .default, before: Date() + 0.05)
        }
        check(medium.timeControlStatus == .playing, "\(file) starts")
        let during = try chime(80)
        check(during == 0 && session.category == .playback, "a chime leaves \(file) playing")
        if file == "clip.mp4" {
          let second = SoundPlayer(device: peerDevice) { dir.appendingPathComponent($0) }
          second.send([.play(id: 1, src: "click.wav", at: peerTime, values: even, ambient: true)])
          waitForFile("click.wav", in: second)
          check(session.category == .playback, "a new player leaves existing video on playback")
          second.close()
        }
        medium.pause()
        repeated.disableLooping()
      }

      try session.setCategory(.ambient, mode: .moviePlayback, options: [])
      let reset = try chime(77)
      check(reset == 1 && session.mode == .default, "a chime uses the default mode")
      for reason: AVAudioSession.RouteChangeReason in [.categoryChange, .newDeviceAvailable] {
        try session.setCategory(.ambient, mode: .default)
        player.send([hit(78, 0)])
        try render(100)
        check(session.category == .playback, "the instrument raised playback")
        center.post(
          name: AVAudioSession.routeChangeNotification, object: session,
          userInfo: [AVAudioSessionRouteChangeReasonKey: reason.rawValue])
        let afterChange = try chime(79)
        check(
          afterChange == 0 && session.category == .playback,
          "a chime leaves an external change alone: \(reason)")
      }
      try render(5500)
      for (lose, regain) in [
        ({ interrupt(.began) }, { interrupt(.ended) }),
        (
          { center.post(name: UIApplication.didEnterBackgroundNotification, object: nil) },
          { center.post(name: UIApplication.willEnterForegroundNotification, object: nil) }
        ),
      ] {
        clock.starts = 0
        start = left.count
        let id = UInt64(clock.now)
        player.send([
          .play(id: id, src: "hum.wav", at: clock.now, values: even),
          .play(id: id + 1, src: "click.wav", at: clock.now + 200, values: even),
          .play(id: id + 2, src: "click.wav", at: clock.now + 600, values: even),
        ])
        try render(50)
        lose()
        try render(350)
        check(clock.starts == 1, "a waiting hit leaves a lost output alone, \(clock.starts) starts")
        regain()
        try render(300)
        let heard = onsets(from: start)
        check(heard.count == 2 && abs(heard[1] - 600) < 3, "only the later hit plays: \(heard)")
        lose()
        player.send([.play(id: id + 3, src: "click.wav", at: clock.now, values: even)])
        try render(50)
        check(clock.starts == 3, "a new sound takes the output back, \(clock.starts) starts")
        lose()
        player.send([.play(id: id + 4, src: "loop.wav", at: clock.now, values: even, looped: true)])
        try render(200)
        lose()
        try render(200)
        check(!sounds(), "a loop leaves a lost output alone")
        regain()
        try render(200)
        check(sounds(), "a loop goes on when the output returns")
        player.send([.end(id: id + 4, at: clock.now)])
        lose()
      }
    #endif
    player.close()
    print("sound player passed")
  }
}
