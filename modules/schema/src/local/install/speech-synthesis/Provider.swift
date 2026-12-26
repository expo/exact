import AVFoundation
import ExactAppModules
import ExactModules
import Foundation

final class SpeechSynthesisModule: ExactModule {
  private let reader = SpeechReader()

  func speak(
    context: CallContext, args: LocalSpeechSynthesis_SpeakArgs
  ) async throws -> SpeechUtteranceInfo {
    try await reader.speak(args.text, lang: args.lang, rate: args.rate)
  }

  func speechSynthesisEnd(
    context: CallContext, args: LocalSpeechSynthesis_SpeechSynthesisEndArgs
  ) async throws -> SpeechSynthesisEnd {
    try await reader.end(of: args.utterance)
  }

  func cancelSpeech(context: CallContext, args: LocalSpeechSynthesis_CancelSpeechArgs) async throws
  {
    reader.stop()
  }

  func speechSynthesisState(context: CallContext) -> AsyncStream<SpeechSynthesisState> {
    reader.states()
  }

  override func destroy() {
    reader.close()
  }
}

@MainActor
final class SpeechReader: NSObject, AVSpeechSynthesizerDelegate {
  private let voice = AVSpeechSynthesizer()
  private var pending: CheckedContinuation<SpeechUtteranceInfo, Error>?
  private var active: AVSpeechUtterance?
  private var began = false
  /// How the last utterances ended, for a caller that asks later.
  private var ends = [SpeechSynthesisEnd]()
  private var waiting = [CheckedContinuation<SpeechSynthesisEnd, Never>]()
  private var text: NSString = ""
  private var readers = [UUID: AsyncStream<SpeechSynthesisState>.Continuation]()
  private var state = SpeechSynthesisState(utterance: "", charIndex: 0, charLength: 0) {
    didSet {
      guard state != oldValue else { return }
      for reader in readers.values { reader.yield(state) }
    }
  }

  func states() -> AsyncStream<SpeechSynthesisState> {
    let key = UUID()
    return AsyncStream(bufferingPolicy: .bufferingNewest(1)) { reader in
      readers[key] = reader
      reader.yield(state)
      reader.onTermination = { [weak self] _ in
        Task { @MainActor in self?.readers[key] = nil }
      }
    }
  }

  func speak(_ text: String, lang: String, rate: Double? = nil) async throws -> SpeechUtteranceInfo
  {
    guard !text.isEmpty, !lang.isEmpty else {
      throw ModuleCallError.declaredRefusal(reason: "Supply text and an installed voice language.")
    }
    guard (0.1...10).contains(rate ?? 1) else {
      throw ModuleCallError.declaredRefusal(reason: "Choose a rate from 0.1 to 10.")
    }
    try Task.checkCancellation()
    stop()
    let id = UUID().uuidString
    state = SpeechSynthesisState(utterance: id, charIndex: 0, charLength: 0)
    // A stalled voice lookup must leave Stop and the next lookup free to run.
    return try await withTaskCancellationHandler {
      try await withCheckedThrowingContinuation { reply in
        pending = reply
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
          let selected = AVSpeechSynthesisVoice(language: lang)
          DispatchQueue.main.async { [weak self] in
            self?.begin(text, id: id, voice: selected, rate: rate)
          }
        }
      }
    } onCancel: {
      Task { @MainActor [weak self] in
        if self?.state.utterance == id { self?.stop() }
      }
    }
  }

  private func begin(
    _ text: String, id: String, voice selected: AVSpeechSynthesisVoice?, rate: Double?
  ) {
    guard state.utterance == id, let pending else { return }
    self.pending = nil
    guard let selected else {
      finish()
      pending.resume(
        throwing: ModuleCallError.declaredRefusal(reason: "Install a voice for this language."))
      return
    }
    let next = AVSpeechUtterance(string: text)
    next.voice = selected
    if let rate { next.rate = appleRate(rate) }
    active = next
    self.text = text as NSString
    voice.delegate = self
    voice.speak(next)
    pending.resume(returning: SpeechUtteranceInfo(id: id))
  }

  func end(of id: String) async throws -> SpeechSynthesisEnd {
    if let end = ends.first(where: { $0.utterance == id }) { return end }
    guard active != nil, state.utterance == id else {
      throw ModuleCallError.declaredRefusal(reason: "Pass the ID of one of the last utterances.")
    }
    return await withCheckedContinuation { waiting.append($0) }
  }

  func stop() {
    if let pending {
      self.pending = nil
      finish()
      pending.resume(throwing: CancellationError())
    }
    guard active != nil else { return }
    cancelled()
    voice.stopSpeaking(at: .immediate)
  }

  func close() {
    voice.delegate = nil
    stop()
    for reader in readers.values { reader.finish() }
    readers.removeAll()
  }

  private func finish(_ error: String? = nil) {
    if active != nil {
      let end = SpeechSynthesisEnd(utterance: state.utterance, error: error)
      ends = ends.suffix(31) + [end]
      for caller in waiting { caller.resume(returning: end) }
      waiting.removeAll()
    }
    (active, began) = (nil, false)
    text = ""
    state = SpeechSynthesisState(utterance: "", charIndex: 0, charLength: 0)
  }

  private func cancelled() { finish(began ? "interrupted" : "canceled") }

  private func mark(_ range: NSRange) {
    guard range.location >= 0, range.length > 0, range.location <= text.length,
      range.length <= text.length - range.location,
      !UTF16.isTrailSurrogate(text.character(at: range.location)),
      NSMaxRange(range) == text.length
        || !UTF16.isTrailSurrogate(text.character(at: NSMaxRange(range)))
    else { return }
    state = SpeechSynthesisState(
      utterance: state.utterance, charIndex: Double(range.location),
      charLength: Double(range.length))
  }

  // Compare identity only. Retain the object until delivery so its address cannot be reused.
  private struct Identity: @unchecked Sendable {
    let utterance: AVSpeechUtterance
  }

  private nonisolated func deliver(
    _ word: AVSpeechUtterance, _ change: @escaping @MainActor @Sendable (SpeechReader) -> Void
  ) {
    let key = Identity(utterance: word)
    DispatchQueue.main.async { [weak self] in
      guard let self, key.utterance === active else { return }
      change(self)
    }
  }

  nonisolated func speechSynthesizer(
    _ sender: AVSpeechSynthesizer, didStart utterance: AVSpeechUtterance
  ) {
    deliver(utterance) { $0.began = true }
  }

  nonisolated func speechSynthesizer(
    _ sender: AVSpeechSynthesizer, willSpeakRangeOfSpeechString range: NSRange,
    utterance: AVSpeechUtterance
  ) {
    deliver(utterance) { $0.mark(range) }
  }

  nonisolated func speechSynthesizer(
    _ sender: AVSpeechSynthesizer, didFinish utterance: AVSpeechUtterance
  ) {
    deliver(utterance) { $0.finish() }
  }

  nonisolated func speechSynthesizer(
    _ sender: AVSpeechSynthesizer, didCancel utterance: AVSpeechUtterance
  ) {
    deliver(utterance) { $0.cancelled() }
  }
}

/// `AVSpeechUtterance.rate` for a multiple of the voice's normal speed. Measured with the standard
/// Japanese and English voices: 0 is a little over half the normal speed, 0.5 the normal speed and
/// 1 four times that.
func appleRate(_ rate: Double) -> Float {
  let scale = [
    (0.56, 0), (0.67, 0.1), (0.77, 0.25), (0.91, 0.42), (1, 0.5), (1.29, 0.55), (1.6, 0.6),
    (2.11, 0.7), (2.8, 0.8), (4, 1),
  ]
  guard let next = scale.firstIndex(where: { rate <= $0.0 }) else { return 1 }
  guard next > 0 else { return 0 }
  let (low, high) = (scale[next - 1], scale[next])
  return Float(low.1 + (rate - low.0) / (high.0 - low.0) * (high.1 - low.1))
}
