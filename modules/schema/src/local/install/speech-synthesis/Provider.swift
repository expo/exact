import AVFoundation
import ExactAppModules
import ExactModules
import Foundation

final class SpeechSynthesisModule: ExactModule {
  private let reader = SpeechReader()

  func speak(
    context: CallContext, args: LocalSpeechSynthesis_SpeakArgs
  ) async throws -> SpeechUtteranceInfo {
    try reader.speak(args.text, lang: args.lang)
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
  private var active: AVSpeechUtterance?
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

  func speak(_ text: String, lang: String) throws -> SpeechUtteranceInfo {
    guard !text.isEmpty, !lang.isEmpty, let selected = AVSpeechSynthesisVoice(language: lang) else {
      throw ModuleCallError.declaredRefusal(reason: "Supply text and an installed voice language.")
    }
    stop()
    let next = AVSpeechUtterance(string: text)
    next.voice = selected
    active = next
    self.text = text as NSString
    let id = UUID().uuidString
    state = SpeechSynthesisState(utterance: id, charIndex: 0, charLength: 0)
    voice.delegate = self
    voice.speak(next)
    return SpeechUtteranceInfo(id: id)
  }

  func stop() {
    guard active != nil else { return }
    finish()
    voice.stopSpeaking(at: .immediate)
  }

  func close() {
    voice.delegate = nil
    stop()
    for reader in readers.values { reader.finish() }
    readers.removeAll()
  }

  private func finish() {
    active = nil
    text = ""
    state = SpeechSynthesisState(utterance: "", charIndex: 0, charLength: 0)
  }

  // Compare identity only. Retain the object until delivery so its address cannot be reused.
  private struct Identity: @unchecked Sendable {
    let utterance: AVSpeechUtterance
  }

  private nonisolated func deliver(_ word: AVSpeechUtterance, _ range: NSRange? = nil) {
    let key = Identity(utterance: word)
    DispatchQueue.main.async { [weak self] in
      guard let self, key.utterance === active else { return }
      guard let range else { return finish() }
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
  }

  nonisolated func speechSynthesizer(
    _ sender: AVSpeechSynthesizer, willSpeakRangeOfSpeechString range: NSRange,
    utterance: AVSpeechUtterance
  ) { deliver(utterance, range) }

  nonisolated func speechSynthesizer(
    _ sender: AVSpeechSynthesizer, didFinish utterance: AVSpeechUtterance
  ) {
    deliver(utterance)
  }

  nonisolated func speechSynthesizer(
    _ sender: AVSpeechSynthesizer, didCancel utterance: AVSpeechUtterance
  ) {
    deliver(utterance)
  }
}
