import AVFAudio
import Foundation

#if os(iOS)
  import AVFoundation
  import UIKit

  // A window can open after another window starts a video. All players
  // consult the same holders under the audio session's monitor.
  private final class SoundPlayback {
    let instruments = NSHashTable<SoundPlayer>.weakObjects()
    let media = NSHashTable<AVPlayer>.weakObjects()
  }

  extension AVAudioSession {
    fileprivate var soundPlayback: SoundPlayback? {
      get { objc_getAssociatedObject(self, soundPlaybackKey) as? SoundPlayback }
      set {
        objc_setAssociatedObject(
          self, soundPlaybackKey, newValue, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
      }
    }

    private var soundPlaybackKey: UnsafeRawPointer {
      unsafeBitCast(SoundPlayback.self, to: UnsafeRawPointer.self)
    }
  }
#else
  import AudioToolbox
#endif

/// One operation of the engine's voice table (LLP 1096 D8). Times are milliseconds on
/// the session's clock, which counts the time asleep. Values are gain, playback rate and pan, and
/// a change holds NaN for one it leaves alone.
enum SoundOperation: Sendable {
  case play(
    id: UInt64, src: String, at: Double, values: SIMD3<Double>, looped: Bool = false,
    ambient: Bool = false)
  case change(id: UInt64, values: SIMD3<Double>, ramp: Double)
  case end(id: UInt64, at: Double)
}

/// The clock and the output, which a test replaces to render without a device.
struct SoundDevice: Sendable {
  var now: @Sendable () -> Double = {
    Double(clock_gettime_nsec_np(CLOCK_MONOTONIC_RAW)) / 1_000_000
  }
  /// Starts an engine whose voices are attached.
  var start: @Sendable (AVAudioEngine) throws -> Void = { try $0.start() }
  /// When a finished voice gives its unit back. Rendering without a device plays nothing back.
  var finished = AVAudioPlayerNodeCompletionCallbackType.dataPlayedBack
  /// The length in milliseconds of the slices the output asks for.
  var slice: @Sendable (AVAudioEngine) -> Double = { engine in
    #if os(iOS)
      return AVAudioSession.sharedInstance().ioBufferDuration * 1000
    #else
      var frames: UInt32 = 0
      var size = UInt32(MemoryLayout<UInt32>.size)
      guard let unit = engine.outputNode.audioUnit,
        AudioUnitGetProperty(
          unit, kAudioDevicePropertyBufferFrameSize, kAudioUnitScope_Global, 0, &frames, &size)
          == noErr
      else { return 0 }
      return Double(frames) / engine.outputNode.outputFormat(forBus: 0).sampleRate * 1000
    #endif
  }
  /// When the slice that a node rendered last is heard.
  var heard: @Sendable (AVAudioTime) -> Double? = { time in
    guard time.isHostTimeValid else { return nil }
    // A host time does not count the time asleep.
    let uptime = Double(clock_gettime_nsec_np(CLOCK_UPTIME_RAW)) / 1_000_000
    let slept = Double(clock_gettime_nsec_np(CLOCK_MONOTONIC_RAW)) / 1_000_000 - uptime
    return AVAudioTime.seconds(forHostTime: time.hostTime) * 1000 + slept
  }
}

/// Plays one session's voices. All state belongs to `queue`, so the main thread never waits.
final class SoundPlayer: @unchecked Sendable {
  private struct Glide {
    var from: Double
    var to: Double
    var at: Double
    var ramp = 0.0
    func value(_ now: Double) -> Double {
      ramp > 0 && now < at + ramp ? from + (to - from) * (now - at) / ramp : to
    }
  }

  private final class Unit {
    let node = AVAudioPlayerNode()
    let speed = AVAudioUnitVarispeed()
    let format: AVAudioFormat
    /// Whether the node renders. Playing one waits for a slice, so it stays playing.
    var playing = false
    /// When the rate last changed. The node's clock follows from the next slice.
    var changed = 0.0

    init(_ format: AVAudioFormat, in engine: AVAudioEngine) {
      self.format = format
      engine.attach(node)
      engine.attach(speed)
      engine.connect(node, to: speed, format: format)
      engine.connect(speed, to: engine.mainMixerNode, format: format)
    }

    func set(_ values: [Double], _ now: Double) {
      node.volume = Float(values[0])
      if speed.rate != Float(values[1]) {
        speed.rate = Float(values[1])
        changed = now
      }
      // An input whose pan was never set plays mono 3 dB louder, and setting 0 does not count.
      node.pan = values[2] == 0 ? .ulpOfOne : Float(values[2])
    }

    func play() {
      if !playing { node.play() }
      playing = true
    }

    /// Drops what the node plays or waits to play.
    func silence() {
      let frame = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: 1)!
      frame.frameLength = 1
      for channel in 0..<Int(format.channelCount) { frame.floatChannelData![channel][0] = 0 }
      node.scheduleBuffer(frame, at: nil, options: .interrupts)
    }

    /// The frame on the node's clock that is heard at `due`, and the next one it renders. A host
    /// time instead aborts the app when it falls before the node's first frame. The filter delays
    /// a frame, and at a high rate the node's clock trails the output's: the speed unit then reads
    /// a slice in parts, and the node keeps the time of a later one.
    func frames(at due: Double, slice: Double, _ device: SoundDevice) -> (
      due: Double, next: Double
    )? {
      func read() -> (due: Double, next: Double)? {
        guard let out = speed.lastRenderTime.flatMap(device.heard), let last = node.lastRenderTime,
          last.isSampleTimeValid, let own = device.heard(last), own > device.now() - 50,
          let mine = node.playerTime(forNodeTime: last)
        else { return nil }
        let behind = slice > 0 ? (out - own) / slice : 0
        // The two times can come from neighbouring slices.
        let part = behind - behind.rounded(.down)
        let trail = part < 0.95 ? part * slice : 0
        let wait = due - speed.auAudioUnit.latency * 1000 - trail - own
        let pace = format.sampleRate * Double(speed.rate) / 1000
        return (Double(mine.sampleTime) + wait * pace, Double(mine.sampleTime))
      }
      guard let first = read() else { return nil }
      guard speed.rate >= 2 else { return first }
      // A reading between two parts of a slice comes out early.
      usleep(100)
      guard let second = read(), second.due > first.due else { return first }
      return second
    }
  }

  private struct Voice {
    let src: String
    let at: Double
    /// Whether the clip's first frame follows its last until `end`.
    let looped: Bool
    let ambient: Bool
    var end = Double.infinity
    var glides: [Glide]
    var unit: Unit?
    var scheduled = false
    /// Tells the current start of this voice from one that was replaced.
    var attempt = 0

    mutating func unschedule() {
      scheduled = false
      attempt += 1
    }
  }

  /// How long before its start a voice takes a unit, so that the engine is running by then.
  private static let ahead = 500.0
  /// A hit later than this is dropped.
  private static let lateness = 100.0
  private static let step = 5.0
  private static let idleTime = 5000.0
  /// Units made with the engine. More are added when more voices sound at once.
  private static let ready = 8

  let queue = DispatchQueue(label: "exact.sound", qos: .userInteractive)
  private let device: SoundDevice
  private let locate: @Sendable (String) -> URL?
  private let timer: DispatchSourceTimer
  private var buffers: [String: AVAudioPCMBuffer] = [:]
  private var loading: Set<String> = []
  private var voices: [UInt64: Voice] = [:]
  private var pool: [Unit] = []
  private(set) var engine: AVAudioEngine?
  private var quietSince: Double?
  /// Whether an interruption or the background took the output. A waiting hit does not take it back.
  private var held = false
  private var observers: [NSObjectProtocol] = []

  init(device: SoundDevice = SoundDevice(), locate: @escaping @Sendable (String) -> URL?) {
    self.device = device
    self.locate = locate
    timer = DispatchSource.makeTimerSource(flags: .strict, queue: queue)
    timer.setEventHandler { [weak self] in self?.advance() }
    timer.activate()
    observe()
  }

  deinit { timer.cancel() }

  /// Decodes files and loads the engine's units before the first hit, but opens no output.
  func prepare(_ files: [String]) {
    queue.async { for src in files { self.load(src) } }
  }

  func send(_ operations: [SoundOperation]) {
    queue.async {
      for operation in operations { self.apply(operation) }
      self.advance()
    }
  }

  func close() {
    for observer in observers { NotificationCenter.default.removeObserver(observer) }
    queue.async {
      self.voices = [:]
      self.halt()
      self.timer.cancel()
    }
  }

  func readyToPlay(_ src: String) -> Bool { buffers[src] != nil }

  private func load(_ src: String) {
    guard !readyToPlay(src), loading.insert(src).inserted else { return }
    DispatchQueue.global(qos: .userInitiated).async { [locate, queue, weak self] in
      let result = Result {
        guard let url = locate(src) else { throw CocoaError(.fileNoSuchFile) }
        let file = try AVAudioFile(forReading: url)
        let frames = AVAudioFrameCount(file.length)
        guard let buffer = AVAudioPCMBuffer(pcmFormat: file.processingFormat, frameCapacity: frames)
        else { throw CocoaError(.fileReadCorruptFile) }
        try file.read(into: buffer)
        return buffer
      }
      queue.async {
        guard let self else { return }
        self.loading.remove(src)
        switch result {
        case .success(let buffer):
          self.buffers[src] = buffer
          if self.loading.isEmpty, self.engine == nil { self.build() }
        case .failure(let error):
          NSLog("Sound dropped: %@: %@", src, error.localizedDescription)
          self.voices = self.voices.filter { $0.value.src != src }
        }
        self.advance()
      }
    }
  }

  private func apply(_ operation: SoundOperation) {
    let now = device.now()
    switch operation {
    case .play(let id, let src, let at, let values, let looped, let ambient):
      load(src)
      held = false
      let glides = (0..<3).map { Glide(from: values[$0], to: values[$0], at: at) }
      voices[id] = Voice(src: src, at: at, looped: looped, ambient: ambient, glides: glides)
    case .change(let id, let values, let ramp):
      guard var voice = voices[id] else { return }
      for i in 0..<3 where !values[i].isNaN {
        voice.glides[i] = Glide(
          from: voice.glides[i].value(now), to: values[i], at: now, ramp: ramp)
      }
      if voice.scheduled, !values[1].isNaN, let engine, voice.at - now > 5 * device.slice(engine) {
        // The rate decides on which frame a start is scheduled. A node that is interrupted closer
        // to that frame can play the clip early or twice.
        voice.unit?.silence()
        voice.unschedule()
      }
      voices[id] = voice
      show(voice, now)
    case .end(let id, let at): voices[id]?.end = at
    }
  }

  private func show(_ voice: Voice, _ now: Double) {
    voice.unit?.set(voice.glides.map { $0.value(now) }, now)
  }

  /// Starts, moves and ends the voices that are due, then sleeps until the next one is.
  private func advance() {
    var next = Double.infinity
    // A burst takes longer to start than one voice, which makes none of its hits late.
    var began = device.now()
    var opened = false
    let ordered = voices.sorted {
      if $0.value.at != $1.value.at { return $0.value.at < $1.value.at }
      return !$0.value.ambient && $1.value.ambient
    }
    #if os(iOS)
      var chimeBefore = false
      var instrumentAt: Double?
    #endif
    for (id, _) in ordered {
      guard let voice = voices[id] else { continue }
      let now = device.now()
      if voice.end <= now {
        finish(id)
        continue
      }
      #if os(iOS)
        if soundSession.playback {
          if voice.ambient {
            if voice.at <= now && instrumentAt == voice.at {
              finish(id)
              continue
            }
            chimeBefore = true
          } else {
            instrumentAt = voice.at
          }
        }
        // Wait for a chime's turn to check who holds playback. Preparing the
        // next instrument must not switch the category under that chime.
        if voice.unit == nil && voice.at > now && (voice.ambient || chimeBefore) {
          next = min(next, voice.at, voice.end)
          continue
        }
      #endif
      if let unit = voice.unit {
        next = min(next, voice.end)
        if !voice.scheduled { next = min(next, schedule(id, voice, unit)) }
        if voice.glides.contains(where: { $0.ramp > 0 && $0.at + $0.ramp + Self.step > now }) {
          show(voice, now)
          next = min(next, now + Self.step)
        }
      } else if voice.at - now > Self.ahead {
        next = min(next, voice.at - Self.ahead, voice.end)
      } else {
        let buffer = buffers[voice.src]
        // A loop goes on when its file or the output is there.
        let late = !voice.looped && began - voice.at > Self.lateness
        if !late, !held, !opened || engine?.isRunning == true {
          #if os(iOS)
            if !selectSession(for: voice, ready: buffer != nil, now: now) {
              finish(id)
              continue
            }
          #endif
          if buffer != nil && engine?.isRunning != true {
            opened = true
            open()
            began = device.now()
          }
        }
        if !voice.looped, began - voice.at > Self.lateness {
          NSLog("Sound dropped: %@ was not ready in time", voice.src)
          voices[id] = nil
        } else if let buffer, engine?.isRunning == true || !held {
          begin(id, buffer)
          if let voice = voices[id], let unit = voice.unit {
            next = min(next, schedule(id, voice, unit))
          }
        } else if !voice.looped {
          next = min(next, voice.at + Self.lateness + 1)
        }
      }
    }
    let now = device.now()
    let busy = voices.values.contains { $0.unit != nil }
    #if os(iOS)
      if !busy { leavePlayback() }
    #endif
    if busy {
      quietSince = nil
      if let unit = pool.first(where: { !$0.playing }) {
        unit.play()
        next = now
      }
    } else if let engine, engine.isRunning {
      let since = quietSince ?? now
      quietSince = since
      if now - since >= Self.idleTime {
        engine.stop()
      } else {
        next = min(next, since + Self.idleTime)
      }
    }
    timer.schedule(
      deadline: next.isFinite ? .now() + max(0, next - now) / 1000 : .distantFuture,
      leeway: .nanoseconds(0))
  }

  /// Takes a unit, at best one that plays at the voice's rate already.
  private func begin(_ id: UInt64, _ buffer: AVAudioPCMBuffer) {
    guard var voice = voices[id] else { return }
    guard let engine, engine.isRunning else {
      // A loop waits for the next output.
      if !voice.looped { voices[id] = nil }
      return
    }
    let fits = pool.indices.filter { pool[$0].format == buffer.format }
    let playing = fits.filter { pool[$0].playing }
    let same = playing.last { pool[$0].speed.rate == Float(voice.glides[1].to) }
    let unit =
      (same ?? playing.last ?? fits.last).map { pool.remove(at: $0) }
      ?? Unit(buffer.format, in: engine)
    voice.unit = unit
    voices[id] = voice
    show(voice, max(device.now(), voice.at))
    unit.play()
  }

  /// Schedules a voice once its unit's clock follows the rate, or returns when to look again.
  private func schedule(_ id: UInt64, _ voice: Voice, _ unit: Unit) -> Double {
    guard let engine, let buffer = buffers[voice.src] else { return .infinity }
    let now = device.now()
    var time: AVAudioTime?
    if voice.at > now {
      let slice = device.slice(engine)
      let settled = min(unit.changed + slice + 2, voice.at - 3 * slice)
      if settled > now { return settled }
      guard let frames = unit.frames(at: voice.at, slice: slice, device) else { return now + 1 }
      // The node cuts the start of a clip whose first frame it has passed.
      if frames.due > frames.next {
        let frame = AVAudioFramePosition(frames.due.rounded())
        time = AVAudioTime(sampleTime: frame, atRate: buffer.format.sampleRate)
      }
    }
    voices[id]?.scheduled = true
    let attempt = voice.attempt
    unit.node.scheduleBuffer(
      buffer, at: time, options: voice.looped ? .loops : [],
      completionCallbackType: device.finished
    ) { [weak self] _ in
      guard let self else { return }
      self.queue.async {
        // An engine that stops gives back its loops and the hits that still wait.
        guard let voice = self.voices[id], voice.attempt == attempt, !voice.looped,
          voice.at <= self.device.now()
        else { return }
        self.finish(id)
        self.advance()
      }
    }
    return .infinity
  }

  private func finish(_ id: UInt64) {
    if let unit = voices.removeValue(forKey: id)?.unit { release(unit) }
  }

  private func release(_ unit: Unit) {
    unit.silence()
    pool.append(unit)
  }

  private func build() {
    let engine = AVAudioEngine()
    for format in Set(buffers.values.map(\.format)) {
      pool += (0..<Self.ready).map { _ in Unit(format, in: engine) }
    }
    self.engine = engine
  }

  #if os(iOS)
    private var playingInstrument = false

    private func leavePlayback() {
      guard playingInstrument else { return }
      let session = AVAudioSession.sharedInstance()
      objc_sync_enter(session)
      session.soundPlayback?.instruments.remove(self)
      playingInstrument = false
      objc_sync_exit(session)
    }

    private func canGiveBack(_ session: AVAudioSession, _ now: Double) -> Bool {
      guard let playback = session.soundPlayback, session.mode == .default,
        session.routeSharingPolicy == .default,
        session.categoryOptions == (soundSession.mixes ? .mixWithOthers : [])
      else { return false }
      return !playback.instruments.allObjects.contains { $0 !== self }
        && !playback.media.allObjects.contains { $0.rate != 0 && !$0.isMuted && $0.volume > 0 }
        && !voices.values.contains { !$0.ambient && $0.unit != nil && $0.at <= now && $0.end > now }
    }

    private func endChimes(_ now: Double) {
      for (id, voice) in voices where voice.ambient && voice.at <= now { finish(id) }
    }

    private func selectSession(for voice: Voice, ready: Bool, now: Double) -> Bool {
      if !voice.ambient && !ready { return true }
      let session = AVAudioSession.sharedInstance()
      objc_sync_enter(session)
      defer { objc_sync_exit(session) }
      do {
        let current = session.category
        if !voice.ambient {
          let raising = soundSession.playback && current != .playback
          if raising { endChimes(now) }
          if raising || engine?.isRunning != true { try activateSoundSession(longForm: false) }
          if raising && session.category == .playback { session.soundPlayback = SoundPlayback() }
          if raising || !playingInstrument, let playback = session.soundPlayback {
            playback.instruments.add(self)
            playingInstrument = true
          }
          return true
        }
        if current == .playback {
          guard canGiveBack(session, now) else { return false }
        } else if current != .ambient && current != .soloAmbient {
          return false
        }
        // A chime whose file is loading still loses its turn to playback.
        guard ready else { return true }
        if current == .playback {
          // A later instrument may already have a buffer on a node. Put it back
          // on the clock so that it takes playback when its turn comes.
          for (id, pending) in voices where pending.at > now {
            if let unit = pending.unit {
              release(unit)
              voices[id]?.unit = nil
              voices[id]?.unschedule()
            }
          }
          if !soundSession.mixes {
            engine?.stop()
            try session.setActive(false, options: .notifyOthersOnDeactivation)
          }
        }
        session.soundPlayback = nil
        playingInstrument = false
        if current != .ambient || session.mode != .default || !session.categoryOptions.isEmpty {
          try session.setCategory(.ambient, mode: .default, options: [])
        }
        if engine?.isRunning != true { try session.setActive(true) }
        return true
      } catch {
        NSLog("Sound dropped: %@", error.localizedDescription)
        return false
      }
    }
  #endif

  /// Starts the output.
  private func open() {
    do {
      if engine == nil { build() }
      try engine.map(device.start)
      for unit in pool {
        // A node that played before the engine stopped takes buffers but stays silent.
        unit.node.stop()
        unit.playing = false
      }
    } catch {
      NSLog("Sound dropped: %@", error.localizedDescription)
    }
  }

  /// Ends what sounds, except for the loops. The next start builds an engine for the output that is then current.
  private func halt() {
    for (id, voice) in voices where voice.unit != nil {
      voices[id] = voice.looped || voice.at > device.now() ? voice : nil
      voices[id]?.unit = nil
      voices[id]?.unschedule()
    }
    #if os(iOS)
      leavePlayback()
    #endif
    pool = []
    engine?.stop()
    engine = nil
    quietSince = nil
  }

  private func reopen() {
    halt()
    advance()
  }

  private func observe() {
    let center = NotificationCenter.default
    #if os(iOS)
      func on(_ name: Notification.Name, _ act: @escaping @Sendable (SoundPlayer) -> Void) {
        on(name) { _ in act }
      }
      func on(
        _ name: Notification.Name,
        _ choose: @escaping @Sendable (Notification) -> (@Sendable (SoundPlayer) -> Void)?
      ) {
        observers.append(
          center.addObserver(forName: name, object: nil, queue: nil) { [weak self] note in
            guard let self, let act = choose(note) else { return }
            self.queue.async { act(self) }
          })
      }
      let hold: @Sendable (SoundPlayer) -> Void = {
        $0.held = true
        $0.reopen()
      }
      let resume: @Sendable (SoundPlayer) -> Void = {
        $0.held = false
        $0.advance()
      }
      on(AVAudioSession.interruptionNotification) { note in
        let type = note.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt
        return type == AVAudioSession.InterruptionType.ended.rawValue ? resume : hold
      }
      // AVPlayer can take playback without changing the category or its options.
      on(AVPlayer.rateDidChangeNotification) { note in
        guard let item = note.object as? AVPlayer else { return nil }
        return { player in
          let session = AVAudioSession.sharedInstance()
          objc_sync_enter(session)
          session.soundPlayback?.media.add(item)
          objc_sync_exit(session)
          if item.rate != 0 && !item.isMuted && item.volume > 0 && session.category == .playback {
            player.endChimes(player.device.now())
          }
        }
      }
      @Sendable func forgetPlayback() {
        let session = AVAudioSession.sharedInstance()
        objc_sync_enter(session)
        session.soundPlayback = nil
        objc_sync_exit(session)
      }
      on(AVAudioSession.mediaServicesWereResetNotification) {
        forgetPlayback()
        $0.reopen()
      }
      on(AVAudioSession.routeChangeNotification) { note in
        let reason = (note.userInfo?[AVAudioSessionRouteChangeReasonKey] as? UInt)
          .flatMap(AVAudioSession.RouteChangeReason.init)
        return { player in
          forgetPlayback()
          player.playingInstrument = false
          if AVAudioSession.sharedInstance().category != .ambient {
            player.endChimes(player.device.now())
          }
          if reason == .newDeviceAvailable || reason == .oldDeviceUnavailable { player.reopen() }
        }
      }
      let modes = Bundle.main.object(forInfoDictionaryKey: "UIBackgroundModes") as? [String]
      if modes?.contains("audio") != true {
        on(UIApplication.didEnterBackgroundNotification, hold)
        on(UIApplication.willEnterForegroundNotification, resume)
      }
    #endif
    observers.append(
      center.addObserver(forName: .AVAudioEngineConfigurationChange, object: nil, queue: nil) {
        [weak self] note in
        let changed = (note.object as AnyObject?).map(ObjectIdentifier.init)
        self?.queue.async {
          // A change stops the engine. One that runs has started again since.
          guard let self, let engine = self.engine, changed == ObjectIdentifier(engine),
            !engine.isRunning
          else { return }
          self.reopen()
        }
      })
  }
}
