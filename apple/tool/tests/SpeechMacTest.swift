@main
struct MacSpeech {
  @MainActor static func main() async throws {
    let module = SpeechSynthesisModule()
    let quiet = SpeechSynthesisAudioStatus(
      outputVolumeZero: false, secondaryAudioShouldBeSilencedHint: false)
    var statuses = module.speechSynthesisAudioStatus(context: CallContext()).makeAsyncIterator()
    let first = await statuses.next()
    precondition(first == quiet)
    for policy in [SpeechAudioSession.ambient, .voicePrompt] {
      let spoken = try await module.speak(context: CallContext(), args: .init(audioSession: policy))
      precondition(!spoken.id.isEmpty)
    }
    module.destroy()
    let end = await statuses.next()
    precondition(end == nil)
  }
}
