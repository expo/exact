import AVFoundation

@MainActor class ExactModule {
  func destroy() {}
}
struct TransportPosition { let take: Double, timeMs: Double }
struct CallContext {}
struct LocalAudio_TransportTimeArgs {}
struct LocalAudio_StopTransportArgs {}
enum ModuleCallError: Error {
  case invalidArgument(field: String, detail: String)
  case declaredRefusal(reason: String)
}
struct SoundCue {
  let sample: Int64 = 0
  let atMs: Double
  let gain: Double
}
struct LocalAudio_ScheduleSoundsArgs {
  let durationMs: Int64 = 100
  let cues: [SoundCue]
  let gate: DispatchSemaphore?
  var samples: [String] {
    if let gate {
      precondition(gate.wait(timeout: .now() + 10) == .success)
      gate.signal()
    }
    return ["AEAAwA=="]
  }
}

@MainActor final class AVAudioEngine {
  static var current: AVAudioEngine!
  var isRunning = false
  var player: AVAudioPlayerNode!
  let mainMixerNode: Void = ()
  func attach(_ node: AVAudioPlayerNode) { player = node }
  func connect(_ node: AVAudioPlayerNode, to: Void, format: AVAudioFormat) {
    precondition(format.sampleRate == 48000 && format.channelCount == 1)
  }
  func start() throws {
    Self.current = self
    isRunning = true
  }
  func stop() { isRunning = false }
}

@MainActor final class AVAudioPlayerNode {
  var sampleTime: Int64 = 3000
  var sampleRate = 48000.0
  var playing = false
  var completed: (() -> Void)?
  var lastRenderTime: Int? { playing ? 1 : nil }
  func playerTime(forNodeTime: Int) -> AVAudioPlayerNode? { self }
  func scheduleBuffer(
    _ buffer: AVAudioPCMBuffer, completionCallbackType: AVAudioPlayerNodeCompletionCallbackType,
    completionHandler: @escaping (AVAudioPlayerNodeCompletionCallbackType) -> Void
  ) {
    completed = { completionHandler(.dataPlayedBack) }
    let frames = buffer.floatChannelData![0]
    precondition(buffer.frameLength == 4800 && completionCallbackType == .dataPlayedBack)
    precondition(frames[59] == 0 && frames[60] == 0.75 && frames[61] == -0.75)
  }
  func play() { playing = completed != nil }
}

@main struct AudioTest {
  @MainActor static func main() async throws {
    let module = AudioModule()
    let context = CallContext()
    func start(_ at: Double = 1.25, gate: DispatchSemaphore? = nil) async throws -> Double {
      let cues = [SoundCue(atMs: at, gain: 0.5), SoundCue(atMs: at, gain: 1)]
      return try await module.scheduleSounds(context: context, args: .init(cues: cues, gate: gate))
    }
    func expect(_ take: Double, _ ms: Double) async throws {
      let value = try await module.transportTime(context: context, args: .init())
      precondition(
        value.take == take && value.timeMs == ms, "Expected \(take) at \(ms), got \(value)")
    }

    // Queue the second call on this actor, then hold the detached mix until that call returns.
    let gate = DispatchSemaphore(value: 0)
    let invalid = Task { @MainActor in
      defer { gate.signal() }
      return try? await start(99.999)
    }
    let take = try await start(gate: gate)
    let refused = await invalid.value
    precondition(refused == nil)
    let engine = AVAudioEngine.current!
    try await expect(take, 62.5)
    engine.player.sampleRate = 0
    try await expect(take, 0)
    engine.player.sampleRate = 48000
    engine.stop()
    try await expect(0, 0)

    let next = try await start()
    let current = AVAudioEngine.current!
    current.player.completed!()
    let deadline = ContinuousClock.now + .seconds(10)
    while current.isRunning && ContinuousClock.now < deadline { await Task.yield() }
    try await expect(next, 100)

    for destroy in [false, true] {
      _ = try await start()
      let hold = DispatchSemaphore(value: 0)
      let stop = Task { @MainActor in
        defer { hold.signal() }
        if destroy {
          module.destroy()
        } else {
          try await module.stopTransport(context: context, args: .init())
        }
      }
      let cancelled = try? await start(gate: hold)
      try await stop.value
      precondition(cancelled == nil && !AVAudioEngine.current.isRunning)
      try await expect(0, 0)
    }
  }
}
