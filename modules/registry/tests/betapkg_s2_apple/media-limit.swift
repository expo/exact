import AVFoundation
import ExactModules
import os

private final class Activation: ExactMediaAudioSessionActivation {
  let released = DispatchSemaphore(value: 0)

  func activate() throws {}
  func deactivate() { released.signal() }
  func didRelease() async -> Bool {
    await withCheckedContinuation { reply in
      DispatchQueue.global().async {
        reply.resume(returning: self.released.wait(timeout: .now() + 3) == .success)
      }
    }
  }
}

@main
struct Probe {
  static func main() async throws {
    let checks = Checks()
    try await exercise(checks)
    checks.finish()
  }

  static func exercise(_ checks: Checks) async throws {
    let audio = Activation()
    let sessions = ExactMediaAudioSessions(activation: audio)
    let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: root) }
    let session = ExactMediaSession(audioSessions: sessions, tempDirectory: root)
    let input = OSAllocatedUnfairLock<AVAudioRecorder?>(initialState: nil)
    let center = NotificationCenter.default
    let token = center.addObserver(forName: .init("VoiceInputWritten"), object: nil, queue: nil) {
      event in
      let recorder = event.object as? AVAudioRecorder
      input.withLock { $0 = recorder }
    }
    defer { center.removeObserver(token) }

    func start() async throws -> AVAudioRecorder {
      try await session.startAudioRecording(context: context(), args: .init())
      return input.withLock { $0! }
    }
    func stop() async throws -> RecordingOutput {
      try await session.stopAudioRecording(context: context(), args: .init())
    }
    let first = try await start()
    checks.that(first.limit == 600 && sessions.holderCount == 1, "missing recorder limit or hold")
    let callback = first.delegate
    first.stop()
    callback?.audioRecorderDidFinishRecording?(first, successfully: true)
    checks.that(
      await audio.didRelease() && sessions.holderCount == 0,
      "a finished recording held audio until Stop")
    do {
      _ = try await start()
      checks.that(false, "a new recording replaced an uncollected take")
    } catch ModuleCallError.custom(code: "AlreadyRecording", message: _) {}
    let clip = try await stop()
    checks.that(clip.durationMs == 1000, "duration differs from one second of samples")
    let bytes = try await session.readFile(clip.path!)
    let expected = try Data(contentsOf: first.url)
    checks.that(!bytes.isEmpty && bytes == expected, "the capped take was lost")
    let track = try AVAudioFile(forReading: first.url)
    let samples = AVAudioPCMBuffer(pcmFormat: track.processingFormat, frameCapacity: 48_000)!
    try track.read(into: samples)
    let channel = UnsafeBufferPointer(
      start: samples.floatChannelData![0], count: Int(samples.frameLength))
    checks.that(
      channel.count == 48_000 && channel.contains { abs($0) > 0.1 },
      "the capped take did not decode to one second of audible samples")
    do {
      _ = try await stop()
      checks.that(false, "Stop returned the capped take twice")
    } catch ModuleCallError.custom(code: "NotRecording", message: _) {}

    let second = try await start()
    callback?.audioRecorderDidFinishRecording?(first, successfully: false)
    checks.that(sessions.holderCount == 1, "a late finish released another take")
    if #available(iOS 27, *) {
      center.post(
        name: AVAudioSession.didBecomeInactiveNotification, object: AVAudioSession.sharedInstance())
    } else {
      center.post(
        name: AVAudioSession.interruptionNotification, object: AVAudioSession.sharedInstance(),
        userInfo: [
          AVAudioSessionInterruptionTypeKey: AVAudioSession.InterruptionType.began.rawValue
        ])
    }
    checks.that(
      await audio.didRelease() && sessions.holderCount == 0,
      "an interruption left the microphone held")
    let partial = try await stop()
    checks.that(
      partial.durationMs == 1000 && partial.path != clip.path && second.delegate == nil,
      "an interruption lost the partial take")

    let failed = try await start()
    failed.delegate?.audioRecorderEncodeErrorDidOccur?(failed, error: nil)
    checks.that(await audio.didRelease(), "an encoder failure left the microphone held")
    do {
      _ = try await stop()
      checks.that(false, "a failed encoder returned a clip")
    } catch ModuleCallError.custom(code: "RecordingFailed", message: _) {}
    let reread = try await session.readFile(clip.path!)
    checks.that(
      reread == expected && !FileManager.default.fileExists(atPath: failed.url.path),
      "an encoder failure damaged an earlier take or kept a failed file")

    let last = try await start()
    last.stop()
    last.delegate?.audioRecorderDidFinishRecording?(last, successfully: true)
    await session.destroy(sessionId: 1)
    let remaining = try FileManager.default.contentsOfDirectory(atPath: root.path)
    checks.that(
      remaining.isEmpty && sessions.holderCount == 0, "destroy kept a file or an audio hold")
  }
}
