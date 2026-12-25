import AVFAudio
import Foundation

#if os(iOS)
  import UIKit
#else
  import AudioToolbox
#endif

/// One operation of the engine's voice table (LLP 1096 D8). Times are milliseconds of device
/// uptime. Values are gain, playback rate and pan, and a change holds NaN for one it leaves alone.
enum SoundOperation: Sendable {
  case play(id: UInt64, src: String, at: Double, values: SIMD3<Double>)
  case change(id: UInt64, values: SIMD3<Double>, ramp: Double)
  case end(id: UInt64, at: Double)
}

/// The clock and the output, which a test replaces to render without a device.
struct SoundDevice: Sendable {
  var now: @Sendable () -> Double = { Double(DispatchTime.now().uptimeNanoseconds) / 1_000_000 }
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
  /// A start `wait` milliseconds away, at uptime `at`, for a node that is playing.
  var time: @Sendable (_ at: Double, _ wait: Double, _ framesPerSecond: Double) -> AVAudioTime = {
    at, _, _ in AVAudioTime(hostTime: AVAudioTime.hostTime(forSeconds: at / 1000))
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
      now < at + ramp ? from + (to - from) * max(0, now - at) / ramp : to
    }
  }

  private final class Unit {
    let node = AVAudioPlayerNode()
    let speed = AVAudioUnitVarispeed()
    let format: AVAudioFormat
    /// Whether the node renders. Playing one waits for a slice, so a unit that ends stays playing.
    var playing = false

    init(_ format: AVAudioFormat, in engine: AVAudioEngine) {
      self.format = format
      engine.attach(node)
      engine.attach(speed)
      engine.connect(node, to: speed, format: format)
      engine.connect(speed, to: engine.mainMixerNode, format: format)
    }

    func set(_ values: [Double]) {
      node.volume = Float(values[0])
      speed.rate = Float(values[1])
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

    func rewind() {
      node.stop()
      speed.reset()
      playing = false
    }

    /// How many milliseconds after its host time a node just played starts a buffer: the filter's
    /// delay, and at a high rate the time by which the node's clock trails the output's. The speed
    /// unit then reads a slice in parts, and the node keeps the time of a later one.
    func lead(slice: Double) -> Double {
      let filter = speed.auAudioUnit.latency * 1000
      func trail() -> Double? {
        guard let out = speed.lastRenderTime, let own = node.lastRenderTime,
          out.isHostTimeValid, own.isHostTimeValid
        else { return nil }
        let behind =
          (AVAudioTime.seconds(forHostTime: out.hostTime)
            - AVAudioTime.seconds(forHostTime: own.hostTime)) * 1000 / slice
        // The two times can come from neighbouring slices.
        let part = behind - behind.rounded(.down)
        return part < 0.95 ? part * slice : 0
      }
      guard slice > 0, var last = trail() else { return filter }
      // A reading between two parts of a slice differs from the next one.
      for _ in 0..<8 {
        usleep(1000)
        guard let next = trail(), abs(next - last) > 0.1 else { break }
        last = next
      }
      return filter + last
    }
  }

  private struct Voice {
    let src: String
    let at: Double
    var end = Double.infinity
    var glides: [Glide]
    var unit: Unit?
    /// Tells the current start of this voice from one that a new rate replaced.
    var attempt = 0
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

  private func load(_ src: String) {
    guard buffers[src] == nil, loading.insert(src).inserted else { return }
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
    case .play(let id, let src, let at, let values):
      load(src)
      let glides = (0..<3).map { Glide(from: values[$0], to: values[$0], at: at) }
      voices[id] = Voice(src: src, at: at, glides: glides)
    case .change(let id, let values, let ramp):
      guard var voice = voices[id] else { return }
      for i in 0..<3 where !values[i].isNaN {
        voice.glides[i] = Glide(
          from: voice.glides[i].value(now), to: values[i], at: now, ramp: ramp)
      }
      if voice.at > now, let unit = voice.unit {
        // The rate decides how early a start is scheduled.
        voice.unit = nil
        release(unit)
      }
      voices[id] = voice
      show(voice, now)
    case .end(let id, let at): voices[id]?.end = at
    }
  }

  private func show(_ voice: Voice, _ now: Double) {
    voice.unit?.set(voice.glides.map { $0.value(now) })
  }

  /// Starts, moves and ends the voices that are due, then sleeps until the next one is.
  private func advance() {
    var next = Double.infinity
    // A burst takes longer to start than one voice, which makes none of its hits late.
    var began = device.now()
    for (id, voice) in voices.sorted(by: { $0.value.at < $1.value.at }) {
      let now = device.now()
      if voice.end <= now {
        finish(id)
      } else if voice.unit != nil {
        next = min(next, voice.end)
        if voice.glides.contains(where: { $0.ramp > 0 && $0.at + $0.ramp + Self.step > now }) {
          show(voice, now)
          next = min(next, now + Self.step)
        }
      } else if voice.at - now > Self.ahead {
        next = min(next, voice.at - Self.ahead, voice.end)
      } else {
        let buffer = buffers[voice.src]
        if buffer != nil, began - voice.at <= Self.lateness, engine?.isRunning != true {
          open()
          began = device.now()
        }
        if began - voice.at > Self.lateness {
          NSLog("Sound dropped: %@ was not ready in time", voice.src)
          voices[id] = nil
        } else if let buffer {
          begin(id, buffer)
          next = min(next, now + Self.step)
        } else {
          next = min(next, voice.at + Self.lateness + 1)
        }
      }
    }
    let now = device.now()
    if voices.values.contains(where: { $0.unit != nil }) {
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

  private func begin(_ id: UInt64, _ buffer: AVAudioPCMBuffer) {
    guard var voice = voices[id], let engine, engine.isRunning else {
      voices[id] = nil
      return
    }
    let at = pool.lastIndex { $0.format == buffer.format }
    let unit = at.map { pool.remove(at: $0) } ?? Unit(buffer.format, in: engine)
    voice.unit = unit
    voice.attempt += 1
    voices[id] = voice
    let now = device.now()
    show(voice, max(now, voice.at))
    var time: AVAudioTime?
    if voice.at > now {
      // A node measures its schedule from where it began to play at this rate.
      unit.rewind()
      unit.play()
      let due = voice.at - unit.lead(slice: device.slice(engine))
      let wait = due - device.now()
      if wait > 0 { time = device.time(due, wait, buffer.format.sampleRate * voice.glides[1].to) }
    } else {
      unit.play()
    }
    let attempt = voice.attempt
    unit.node.scheduleBuffer(
      buffer, at: time, options: [], completionCallbackType: device.finished
    ) { [weak self] _ in
      guard let self else { return }
      self.queue.async {
        guard self.voices[id]?.attempt == attempt else { return }
        self.finish(id)
        self.advance()
      }
    }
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

  /// Starts the output.
  private func open() {
    do {
      #if os(iOS)
        try Self.activate()
      #endif
      if engine == nil { build() }
      try engine.map(device.start)
      for unit in pool { unit.rewind() }
    } catch {
      NSLog("Sound dropped: %@", error.localizedDescription)
    }
  }

  /// Ends what sounds. The next start builds an engine for the output that is then current.
  private func halt() {
    for (id, voice) in voices where voice.unit != nil {
      voices[id] = voice.at > device.now() ? voice : nil
      voices[id]?.unit = nil
    }
    pool = []
    engine?.stop()
    engine = nil
    quietSince = nil
  }

  private func observe() {
    let center = NotificationCenter.default
    func on(_ name: Notification.Name, _ when: @escaping @Sendable (Notification) -> Bool) {
      observers.append(
        center.addObserver(forName: name, object: nil, queue: nil) { [weak self] note in
          guard let self, when(note) else { return }
          self.queue.async {
            self.halt()
            self.advance()
          }
        })
    }
    #if os(iOS)
      on(AVAudioSession.interruptionNotification) { _ in true }
      on(AVAudioSession.mediaServicesWereResetNotification) { _ in true }
      on(AVAudioSession.routeChangeNotification) { note in
        let reason = note.userInfo?[AVAudioSessionRouteChangeReasonKey] as? UInt
        return [.newDeviceAvailable, .oldDeviceUnavailable].contains(
          reason.flatMap(AVAudioSession.RouteChangeReason.init))
      }
      let modes = Bundle.main.object(forInfoDictionaryKey: "UIBackgroundModes") as? [String]
      if modes?.contains("audio") != true {
        on(UIApplication.didEnterBackgroundNotification) { _ in true }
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
          self.halt()
          self.advance()
        }
      })
  }

  #if os(iOS)
    /// The session follows `audio_session` in app.json. A category that a player or a recording
    /// chose stays.
    private static func activate() throws {
      let session = AVAudioSession.sharedInstance()
      let category: AVAudioSession.Category = soundSession.playback ? .playback : .ambient
      if [.ambient, .soloAmbient].contains(session.category), session.category != category {
        try session.setCategory(category, options: soundSession.mixes ? [.mixWithOthers] : [])
      }
      try session.setActive(true)
    }
  #endif
}
