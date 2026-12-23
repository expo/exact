import AVFoundation
import ExactModules

@MainActor
final class MeteredExactMediaModule: ExactMediaModule {
  private var readers: [UUID: AsyncStream<Double>.Continuation] = [:]
  private var sampling: Task<Void, Never>?
  private var active = false

  func audioLevel(context _: CallContext) -> AsyncStream<Double> {
    let id = UUID()
    let pair = AsyncStream<Double>.makeStream(bufferingPolicy: .bufferingNewest(1))
    readers[id] = pair.continuation
    pair.continuation.onTermination = { [weak self] _ in
      Task { @MainActor in
        guard let self else { return }
        self.readers[id] = nil
        if self.readers.isEmpty { self.endSampling() }
      }
    }
    pair.continuation.yield(0)
    observe()
    return pair.stream
  }

  override func startAudioRecording(
    context call: CallContext, args: ExactMedia_StartAudioRecordingArgs
  ) async throws {
    try await super.startAudioRecording(context: call, args: args)
    active = true
    observe()
  }

  override func stopAudioRecording(
    context call: CallContext, args: ExactMedia_StopAudioRecordingArgs
  ) async throws -> RecordingOutput {
    active = false
    endSampling()
    return try await super.stopAudioRecording(context: call, args: args)
  }

  private func observe() {
    guard active, !readers.isEmpty, sampling == nil else { return }
    session.withRecorder { $0.isMeteringEnabled = true }
    sampling = Task { [weak self] in
      while !Task.isCancelled {
        do { try await Task.sleep(for: .milliseconds(60)) } catch { return }
        guard !Task.isCancelled, let self else { return }
        let db = self.session.withRecorder { recorder in
          guard recorder.isRecording else { return Float.nan }
          recorder.updateMeters()
          return recorder.peakPower(forChannel: 0)
        }
        guard let db, db.isFinite else {
          self.endSampling()
          return
        }
        let peak = db <= -160 ? 0 : pow(10, Double(min(db, 0)) / 20)
        for reader in self.readers.values { reader.yield(peak) }
      }
    }
  }

  private func endSampling() {
    sampling?.cancel()
    sampling = nil
    session.withRecorder { $0.isMeteringEnabled = false }
    for reader in readers.values { reader.yield(0) }
  }

  override func destroy() {
    endSampling()
    for reader in readers.values { reader.finish() }
    readers.removeAll()
    super.destroy()
  }
}
