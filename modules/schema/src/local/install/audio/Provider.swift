import AVFoundation
import ExactAppModules
import ExactModules
import Foundation

final class AudioModule: ExactModule {
  private var generation = 0
  private var take = 0
  private var duration = 0.0
  private var playing: (AVAudioEngine, AVAudioPlayerNode)?

  func scheduleSounds(context: CallContext, args: LocalAudio_ScheduleSoundsArgs) async throws
    -> Double
  {
    generation += 1
    let ticket = generation
    let frames = try await Task.detached { try Self.mix(args) }.value
    try Task.checkCancellation()
    guard generation == ticket else { throw CancellationError() }

    guard let format = AVAudioFormat(standardFormatWithSampleRate: 48000, channels: 1),
      let buffer = AVAudioPCMBuffer(
        pcmFormat: format, frameCapacity: AVAudioFrameCount(frames.count)),
      let output = buffer.floatChannelData
    else { throw ModuleCallError.declaredRefusal(reason: "Cannot allocate audio buffer.") }
    buffer.frameLength = buffer.frameCapacity
    output[0].update(from: frames, count: frames.count)
    let engine = AVAudioEngine()
    let player = AVAudioPlayerNode()
    engine.attach(player)
    engine.connect(player, to: engine.mainMixerNode, format: format)
    try engine.start()
    playing?.0.stop()
    playing = (engine, player)
    duration = Double(args.durationMs)
    take = ticket
    player.scheduleBuffer(buffer, completionCallbackType: .dataPlayedBack) { [weak self] _ in
      Task { @MainActor in
        guard let self, self.take == ticket else { return }
        self.playing?.0.stop()
        self.playing = nil
      }
    }
    player.play()
    return Double(ticket)
  }

  func transportTime(context: CallContext, args: LocalAudio_TransportTimeArgs) async throws
    -> TransportPosition
  {
    var ms = duration
    if let (_, player) = playing {
      let time = player.lastRenderTime.flatMap { player.playerTime(forNodeTime: $0) }
      ms = time.map { Double($0.sampleTime) * 1000 / $0.sampleRate } ?? 0
    }
    return TransportPosition(take: Double(take), timeMs: min(duration, max(0, ms)))
  }

  func stopTransport(context: CallContext, args: LocalAudio_StopTransportArgs) async throws {
    stop()
  }

  override func destroy() { stop() }

  private func stop() {
    generation += 1
    take = 0
    duration = 0
    playing?.0.stop()
    playing = nil
  }

  nonisolated private static func mix(_ args: LocalAudio_ScheduleSoundsArgs) throws -> [Float] {
    let invalid = ModuleCallError.invalidArgument(
      field: "samples", detail: "Check the sample bank and cue bounds.")
    guard (1...10000).contains(args.durationMs), (1...16).contains(args.samples.count),
      (1...128).contains(args.cues.count), args.samples.reduce(0, { $0 + $1.utf8.count }) <= 128000
    else { throw invalid }
    let bank = try args.samples.map { sample -> [Float] in
      guard let data = Data(base64Encoded: sample), !data.isEmpty, data.count.isMultiple(of: 2),
        data.base64EncodedString() == sample
      else { throw invalid }
      return stride(from: 0, to: data.count, by: 2).map { i in
        let bits = UInt16(data[i]) | UInt16(data[i + 1]) << 8
        return Float(Int16(bitPattern: bits)) / 32768
      }
    }
    var frames = [Float](repeating: 0, count: Int(args.durationMs) * 48)
    for cue in args.cues {
      guard bank.indices.contains(Int(cue.sample)), (0...1).contains(cue.gain),
        (0..<Double(args.durationMs)).contains(cue.atMs)
      else { throw invalid }
      let start = Int((cue.atMs * 48).rounded())
      let sound = bank[Int(cue.sample)]
      guard start + sound.count <= frames.count else { throw invalid }
      for i in sound.indices { frames[start + i] += sound[i] * Float(cue.gain) }
    }
    return frames.map { min(1, max(-1, $0)) }
  }
}
