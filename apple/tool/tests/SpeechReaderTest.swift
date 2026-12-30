import AppKit
import Foundation
import os

@MainActor class ExactModule {
  func destroy() {}
}
struct CallContext {}
struct LocalSpeechSynthesis_SpeakArgs {
  let text = "tea", lang = "en"
  let rate: Double? = nil
  let voice: String? = nil
  let queue: Bool? = nil
  let audioSession: SpeechAudioSession?
}
struct LocalSpeechSynthesis_EnqueueSpeechArgs {
  let text, lang: String
  let voice: String?
}
struct LocalSpeechSynthesis_PauseSpeechArgs { let id: String }
struct LocalSpeechSynthesis_ResumeSpeechArgs { let id: String }
struct LocalSpeechSynthesis_SpeechSynthesisEndArgs { let utterance: String }
struct LocalSpeechSynthesis_CancelSpeechArgs { let id: String? }

struct SpeechUtteranceInfo: Sendable {
  let id: String
}

struct SpeechSynthesisEnd: Sendable, Equatable {
  let utterance: String
  let error: String?
}

struct SpeechSynthesisState: Equatable {
  let utterance: String
  let charIndex, charLength: Double
  let paused: Bool
}

struct SpeechSynthesisVoice: Sendable {
  let voiceURI, name, lang, quality: String
  let localService, `default`: Bool
}

enum SpeechAudioSession { case ambient, voicePrompt }

final class ExactAudioHold {
  enum Policy { case ambient, voicePrompt }
  static let failures = OSAllocatedUnfairLock(initialState: [any Error]())
  let policy: Policy
  private(set) var ended = false

  init(_ policy: Policy) throws {
    try Self.failures.withLock { errors in
      if !errors.isEmpty { throw errors.removeFirst() }
    }
    self.policy = policy
  }
  func end() { ended = true }
}

enum ModuleCallError: Error {
  case busy(resource: String)
  case invalidArgument(field: String, detail: String)
  case declaredRefusal(reason: String)
}

protocol AVSpeechSynthesizerDelegate {}
struct AVSpeechSynthesisVoice {
  static let unblock = DispatchSemaphore(value: 0)
  static let releaseHead = DispatchSemaphore(value: 0)
  static let started = AsyncStream<Void>.makeStream()
  enum Quality { case premium, enhanced }
  let identifier = "tea"
  let name = "Tea"
  let language = "ja-JP"
  let quality = Quality.premium
  static let installed = OSAllocatedUnfairLock(initialState: true)
  static func speechVoices() -> [Self] {
    precondition(!Thread.isMainThread)
    return [Self(identifier: "tea")].compactMap { $0 }
  }
  init?(identifier: String) {
    guard Self.installed.withLock({ $0 }) && identifier == self.identifier else { return nil }
  }
  init?(language: String?) {
    guard let language else { return }
    if language == "missing" { return nil }
    if language.hasPrefix("head") {
      Self.started.continuation.yield()
      Self.releaseHead.wait()
      if language == "head-missing" { return nil }
    }
    if language == "blocked" {
      Self.started.continuation.yield()
      Self.unblock.wait()
    }
  }
}

class AVSpeechUtterance {
  var voice: AVSpeechSynthesisVoice?
  var rate: Float = 0.5
  let speechString: String
  init(string: String) { speechString = string }
}

class AVSpeechSynthesizer {
  static let availableVoicesDidChangeNotification = Notification.Name("voices")
  enum Boundary { case immediate }
  weak var delegate: SpeechReader?
  var spoken = [AVSpeechUtterance]()
  func speak(_ utterance: AVSpeechUtterance) { spoken.append(utterance) }
  var isPaused = false
  var accepts = true
  func pauseSpeaking(at: Boundary) -> Bool {
    isPaused = accepts
    return accepts
  }
  func continueSpeaking() -> Bool {
    if accepts { isPaused = false }
    return accepts
  }
  var onStop: (() -> Void)?
  func stopSpeaking(at: Boundary) { onStop?() }
}

struct SpeechSynthesisAudioStatus: Equatable {
  let outputVolumeZero, secondaryAudioShouldBeSilencedHint: Bool
}

final class AVAudioSession: NSObject {
  @MainActor static let shared = AVAudioSession()
  @MainActor static func sharedInstance() -> AVAudioSession { shared }
  static let routeChangeNotification = Notification.Name("route")
  static let silenceSecondaryAudioHintNotification = Notification.Name("hint")
  @objc dynamic var outputVolume: Float = 0
  var secondaryAudioShouldBeSilencedHint = false
}

extension SpeechSynthesisModule {
  fileprivate var audioObservers: [AnyObject] { monitor!.audioObservers }
}

extension SpeechAudioMonitor {
  fileprivate var audioObservers: [AnyObject] { [volume!] + observers }
}

private final class WeakObserver {
  weak var token: AnyObject?
  init(_ token: AnyObject) { self.token = token }
}

@MainActor
func checkAudioStatus() async {
  let session = AVAudioSession.sharedInstance()
  let module = SpeechSynthesisModule()
  func expect(_ status: SpeechSynthesisAudioStatus?, _ zero: Bool, _ hint: Bool) {
    precondition(
      status
        == SpeechSynthesisAudioStatus(
          outputVolumeZero: zero, secondaryAudioShouldBeSilencedHint: hint))
  }
  let tokens: [WeakObserver]
  do {
    var second: AsyncStream<SpeechSynthesisAudioStatus>.Iterator
    do {
      var first = module.speechSynthesisAudioStatus(context: CallContext()).makeAsyncIterator()
      expect(await first.next(), true, false)
      session.outputVolume = 0.01
      expect(await first.next(), false, false)
      session.secondaryAudioShouldBeSilencedHint = true
      NotificationCenter.default.post(
        name: AVAudioSession.silenceSecondaryAudioHintNotification, object: session)
      expect(await first.next(), false, true)
      session.secondaryAudioShouldBeSilencedHint = false
      NotificationCenter.default.post(name: SpeechReader.activation, object: nil)
      expect(await first.next(), false, false)
      session.secondaryAudioShouldBeSilencedHint = true
      NotificationCenter.default.post(name: AVAudioSession.routeChangeNotification, object: session)
      expect(await first.next(), false, true)
      tokens = module.audioObservers.map(WeakObserver.init)
      precondition(tokens.count == 4)
      second = module.speechSynthesisAudioStatus(context: CallContext()).makeAsyncIterator()
      expect(await second.next(), false, true)
      session.outputVolume = 0
      expect(await first.next(), true, true)
      expect(await second.next(), true, true)
    }
    session.outputVolume = 1
    expect(await second.next(), false, true)
    precondition(tokens.allSatisfy { $0.token != nil })
  }
  while tokens.contains(where: { $0.token != nil }) { await Task.yield() }

  session.secondaryAudioShouldBeSilencedHint = false
  var reopened = module.speechSynthesisAudioStatus(context: CallContext()).makeAsyncIterator()
  expect(await reopened.next(), false, false)
  session.outputVolume = 0
  expect(await reopened.next(), true, false)
  session.secondaryAudioShouldBeSilencedHint = true
  NotificationCenter.default.post(name: AVAudioSession.routeChangeNotification, object: session)
  expect(await reopened.next(), true, true)
  module.destroy()
  let end = await reopened.next()
  precondition(end == nil)
}

@main
struct ReadAlong {
  @MainActor static func main() async throws {
    DispatchQueue.main.asyncAfter(deadline: .now() + 10) {
      print("Speech request did not retire")
      exit(1)
    }
    await checkAudioStatus()
    precondition(SpeechReader.activation == NSApplication.didBecomeActiveNotification)
    let reader = SpeechReader()
    var states = reader.states().makeAsyncIterator()
    let idle = await states.next()!
    precondition(idle.utterance.isEmpty)
    var lookups = AVSpeechSynthesisVoice.started.stream.makeAsyncIterator()
    let stalled = Task { try await reader.speak("stalled", lang: "blocked") }
    await lookups.next()
    let first = try await reader.speak("🍵を飲む", lang: "ja-JP")
    guard case .failure(is CancellationError) = await stalled.result else { fatalError() }
    let voice = reader.output
    precondition(voice.spoken.count == 1)
    AVSpeechSynthesisVoice.unblock.signal()
    let old = voice.spoken[0]
    func range(_ u: AVSpeechUtterance, _ start: Int, _ length: Int) {
      reader.speechSynthesizer(
        voice, willSpeakRangeOfSpeechString: NSRange(location: start, length: length), utterance: u)
    }
    func check(_ id: String = "", _ start: Double = 0, _ length: Double = 0, paused: Bool = false)
      async
    {
      await withCheckedContinuation { done in DispatchQueue.main.async { done.resume() } }
      var sample = reader.states().makeAsyncIterator()
      let state = await sample.next()
      precondition(
        state
          == SpeechSynthesisState(
            utterance: id, charIndex: start, charLength: length, paused: paused))
    }
    await check()
    reader.speechSynthesizer(voice, didStart: old)
    range(old, 2, 1)
    range(old, 0, 1)
    range(old, 1, 2)
    range(old, 4, 2)
    await check(first.id, 2, 1)
    precondition(reader.control(first.id, pause: true))
    reader.speechSynthesizer(voice, didPause: old)
    await check(first.id, 2, 1, paused: true)
    for uri in ["missing", ""] {
      do {
        _ = try await reader.speak("B", lang: "missing", uri: uri)
        fatalError("Accepted an unavailable replacement")
      } catch is ModuleCallError {}
      await check(first.id, 2, 1, paused: true)
    }
    let next = try await reader.speak("本を読む", lang: "ja-JP")
    precondition(next.id != first.id)
    precondition(!voice.isPaused && !reader.control(first.id, pause: false))
    let current = voice.spoken[1]
    reader.speechSynthesizer(voice, didStart: current)
    range(current, 3, 1)
    reader.speechSynthesizer(voice, didPause: old)
    range(old, 0, 2)
    reader.speechSynthesizer(voice, didFinish: old)
    reader.speechSynthesizer(voice, didCancel: old)
    reader.stop(id: first.id)
    await check(next.id, 3, 1)
    reader.speechSynthesizer(voice, didFinish: current)
    range(current, 1, 1)
    await check()
    let waiting = try await reader.speak("🍵", lang: "ja-JP")
    reader.stop(id: waiting.id)
    reader.speechSynthesizer(voice, didStart: voice.spoken[2])
    range(voice.spoken[2], 0, 2)
    await check()
    let canceled = try await reader.end(of: waiting.id)
    precondition(canceled.error == "canceled")
    do {
      _ = try await reader.speak("🍵", lang: "missing")
      fatalError("Accepted a missing voice")
    } catch ModuleCallError.declaredRefusal {
      await check()
      precondition(voice.spoken.count == 3)
    }

    let pending = Task { try await reader.speak("pending", lang: "blocked") }
    await lookups.next()
    await check()
    pending.cancel()
    guard case .failure(is CancellationError) = await pending.result else { fatalError() }
    await check()
    AVSpeechSynthesisVoice.unblock.signal()
    let a = try await reader.speak("A", lang: "en")
    let one = voice.spoken.last!
    reader.speechSynthesizer(voice, didStart: one)
    range(one, 0, 1)
    let b = try await reader.speak("B", lang: "en", queue: true)
    let two = voice.spoken.last!
    precondition(two !== one)
    await check(a.id, 0, 1)
    voice.accepts = false
    precondition(!reader.control(a.id, pause: true))
    await check(a.id, 0, 1)
    voice.accepts = true
    precondition(!reader.control(b.id, pause: true))
    precondition(reader.control(a.id, pause: true))
    await check(a.id, 0, 1)
    reader.speechSynthesizer(voice, didPause: one)
    await check(a.id, 0, 1, paused: true)
    precondition(reader.control(a.id, pause: false))
    await check(a.id, 0, 1, paused: true)
    reader.speechSynthesizer(voice, didContinue: one)
    await check(a.id, 0, 1)
    async let bEnd = reader.end(of: b.id)
    reader.speechSynthesizer(voice, didFinish: one)
    let finished = try await reader.end(of: a.id)
    precondition(finished.error == nil)
    await check(a.id, 0, 1)
    reader.stop(id: a.id)
    reader.speechSynthesizer(voice, didStart: two)
    await check(b.id)
    let c = try await reader.speak("C", lang: "en", queue: true)
    let three = voice.spoken.last!
    reader.stop(id: c.id)
    await check(b.id)
    reader.stop(id: b.id)
    reader.speechSynthesizer(voice, didStart: three)
    reader.speechSynthesizer(voice, didFinish: two)
    await check()
    let interrupted = try await bEnd
    let skipped = try await reader.end(of: c.id)
    precondition(interrupted.error == "interrupted" && skipped.error == "canceled")
    reader.close()
    let stopped = await states.next()
    precondition(stopped == idle)
    let end = await states.next()
    precondition(end == nil)
    for outcome in ["head", "head-missing", "head-canceled"] {
      let pair = SpeechReader()
      let head = Task { try await pair.speak("A", lang: outcome) }
      await lookups.next()
      let tail = Task { try await pair.speak("B", lang: "en", queue: true) }
      await pair.waitForTail()
      precondition(pair.output.spoken.isEmpty, outcome)
      if outcome == "head-canceled" {
        head.cancel()
        guard case .failure(is CancellationError) = await head.result else { fatalError() }
        _ = try await tail.value
        AVSpeechSynthesisVoice.releaseHead.signal()
      } else {
        AVSpeechSynthesisVoice.releaseHead.signal()
        if outcome == "head-missing" {
          guard case .failure(ModuleCallError.declaredRefusal) = await head.result else {
            fatalError()
          }
        } else {
          _ = try await head.value
        }
        _ = try await tail.value
      }
      precondition(
        pair.output.spoken.map(\.speechString) == (outcome == "head" ? ["A", "B"] : ["B"]))
      pair.close()
    }
    let catalog = SpeechReader()
    precondition(catalog.watching == nil)
    var voices = catalog.voices().makeAsyncIterator()
    let empty = await voices.next()
    precondition(empty?.isEmpty == true)
    let choice = await voices.next()!.first!
    precondition(choice.voiceURI == "tea" && choice.default && choice.quality == "premium")
    for present in [false, true] {
      AVSpeechSynthesisVoice.installed.withLock { $0 = present }
      NotificationCenter.default.post(
        name: AVSpeechSynthesizer.availableVoicesDidChangeNotification, object: nil)
      let list = await voices.next()!
      precondition(list.count == (present ? 1 : 0))
      do {
        _ = try await catalog.speak("茶", lang: "ja-JP", uri: choice.voiceURI)
        precondition(present && catalog.output.spoken.count == 1)
      } catch ModuleCallError.invalidArgument {
        precondition(!present && catalog.output.spoken.isEmpty)
      }
    }
    precondition(catalog.watching != nil)
    catalog.close()
    precondition(catalog.watching == nil)
    try await endings()
    try await audioSessions()
    try await audioRefusals()
    print("SpeechReader passed")
  }

  @MainActor static func audioRefusals() async throws {
    let module = SpeechSynthesisModule()
    for policy in [SpeechAudioSession.ambient, .voicePrompt] {
      do {
        _ = try await module.speak(context: CallContext(), args: .init(audioSession: policy))
        fatalError("macOS accepted \(policy)")
      } catch ModuleCallError.invalidArgument(field: "audioSession", detail: _) {}
    }
    module.destroy()

    let reader = SpeechReader()
    let voice = reader.output
    let busy = ModuleCallError.busy(resource: "audioSession")
    _ = try await reader.speak("one", lang: "en")
    let blocked = try await reader.speak("two", lang: "en", queue: true, audioSession: .ambient)
    let failed = try await reader.speak(
      "three", lang: "en", queue: true, audioSession: .voicePrompt)
    let tail = try await reader.speak("four", lang: "en", queue: true)
    ExactAudioHold.failures.withLock { $0 = [busy, CocoaError(.featureUnsupported)] }
    reader.speechSynthesizer(voice, didFinish: voice.spoken[0])
    let blockedEnd = try await reader.end(of: blocked.id)
    let failedEnd = try await reader.end(of: failed.id)
    precondition(blockedEnd.error == "audio-busy")
    precondition(failedEnd.error == "audio-hardware")
    precondition(voice.spoken.map(\.speechString) == ["one", "four"])
    reader.speechSynthesizer(voice, didFinish: voice.spoken[1])
    let tailEnd = try await reader.end(of: tail.id)
    precondition(tailEnd.error == nil)

    for policy in [nil, SpeechAudioSession.ambient] {
      let current = try await reader.speak("tea", lang: "en", audioSession: policy)
      let words = voice.spoken.last!
      let hold = reader.hold
      reader.speechSynthesizer(voice, didStart: words)
      ExactAudioHold.failures.withLock { $0 = [busy] }
      do {
        _ = try await reader.speak("coffee", lang: "en", audioSession: .ambient)
        fatalError("Replaced speech while the audio session was busy")
      } catch ModuleCallError.busy(resource: "audioSession") {}
      precondition(voice.spoken.last === words && hold?.ended != true)
      reader.speechSynthesizer(voice, didFinish: words)
      let end = try await reader.end(of: current.id)
      precondition(end.error == nil, "A refused replacement stopped the current word")
    }
    reader.close()
  }

  @MainActor static func audioSessions() async throws {
    let reader = SpeechReader()
    let voice = reader.output
    let auto = try await reader.speak("tea", lang: "en", audioSession: .ambient)
    let first = voice.spoken.last!
    let ambient = reader.hold!
    precondition(ambient.policy == .ambient && !ambient.ended)
    reader.speechSynthesizer(voice, didStart: first)
    voice.onStop = { precondition(!ambient.ended) }
    let listen = try await reader.speak("tea", lang: "en", audioSession: .voicePrompt)
    voice.onStop = nil
    let end = try await reader.end(of: auto.id)
    precondition(ambient.ended && end.error == "interrupted")
    let prompt = reader.hold!
    precondition(prompt.policy == .voicePrompt)
    reader.speechSynthesizer(voice, didCancel: first)
    await withCheckedContinuation { done in DispatchQueue.main.async { done.resume() } }
    precondition(!prompt.ended)
    reader.speechSynthesizer(voice, didFinish: voice.spoken.last!)
    _ = try await reader.end(of: listen.id)
    precondition(prompt.ended)

    let ordinary = try await reader.speak("one", lang: "en")
    let words = voice.spoken.last!
    let queued = try await reader.speak("two", lang: "en", queue: true, audioSession: .ambient)
    _ = try await reader.speak("three", lang: "en", queue: true, audioSession: .voicePrompt)
    precondition(reader.hold == nil && voice.spoken.last === words)
    reader.speechSynthesizer(voice, didFinish: words)
    _ = try await reader.end(of: ordinary.id)
    let second = reader.hold!
    precondition(second.policy == .ambient && voice.spoken.last?.speechString == "two")
    reader.speechSynthesizer(voice, didCancel: voice.spoken.last!)
    _ = try await reader.end(of: queued.id)
    let third = reader.hold!
    precondition(second.ended && third.policy == .voicePrompt && !third.ended)
    reader.close()
    precondition(third.ended)
  }

  @MainActor static func endings() async throws {
    let reader = SpeechReader()
    let voice = reader.output
    func say(_ rate: Double? = nil) async throws -> (id: String, words: AVSpeechUtterance) {
      let info = try await reader.speak("明日は雨です", lang: "ja-JP", rate: rate)
      return (info.id, voice.spoken.last!)
    }
    // The call waits on the main queue before the next event is delivered there.
    func ask(_ id: String) async -> Task<SpeechSynthesisEnd, Error> {
      let answer = Task { try await reader.end(of: id) }
      await withCheckedContinuation { done in DispatchQueue.main.async { done.resume() } }
      return answer
    }
    func expect(_ answer: Task<SpeechSynthesisEnd, Error>, _ id: String, _ error: String?)
      async throws
    {
      let end = try await answer.value
      precondition(end == SpeechSynthesisEnd(utterance: id, error: error), "\(end)")
    }
    let first = try await say(0.6)
    reader.speechSynthesizer(voice, didStart: first.words)
    let replaced = await ask(first.id)
    let queued = try await reader.speak("queued", lang: "en", queue: true)
    let second = try await say()
    try await expect(ask(queued.id), queued.id, "canceled")
    try await expect(replaced, first.id, "interrupted")
    precondition(first.words.rate < 0.1 && second.words.rate == 0.5)
    reader.speechSynthesizer(voice, didCancel: first.words)
    let both = [await ask(second.id), await ask(second.id)]
    reader.speechSynthesizer(voice, didStart: second.words)
    reader.speechSynthesizer(voice, didFinish: second.words)
    reader.speechSynthesizer(voice, didCancel: second.words)
    for answer in both { try await expect(answer, second.id, nil) }
    try await expect(ask(second.id), second.id, nil)
    try await expect(ask(first.id), first.id, "interrupted")

    let waiting = try await say(1)
    precondition(waiting.words.rate == 0.5)
    reader.stop()
    try await expect(ask(waiting.id), waiting.id, "canceled")
    let count = voice.spoken.count
    for rate in [0, 0.09, 10.1, .nan] {
      do {
        _ = try await say(rate)
        fatalError("Accepted the rate \(rate)")
      } catch ModuleCallError.declaredRefusal {}
    }
    precondition(voice.spoken.count == count)
    var rates = [Float]()
    for rate in [0.1, 0.6, 0.8, 1, 1.6, 3, 10] { rates.append(try await say(rate).words.rate) }
    precondition(rates == rates.sorted() && Set(rates).count == rates.count, "\(rates)")
    precondition(rates.first == 0 && rates.last == 1 && abs(rates[4] - 0.6) < 0.001, "\(rates)")

    var ids = [String]()
    for _ in 0..<33 {
      ids.append(try await reader.speak("queued", lang: "en", queue: true).id)
    }
    reader.stop()
    guard case .failure(ModuleCallError.declaredRefusal) = await ask(ids[0]).result else {
      fatalError("Kept the oldest queued utterance")
    }
    for id in ids.dropFirst() { try await expect(ask(id), id, "canceled") }

    let last = try await say()
    for _ in 0..<32 { _ = try await say() }
    try await expect(ask(last.id), last.id, "canceled")
    let open = try await say()
    guard case .failure(ModuleCallError.declaredRefusal) = await ask(last.id).result else {
      fatalError("Kept every utterance")
    }
    let answer = await ask(open.id)
    reader.close()
    try await expect(answer, open.id, "canceled")
  }
}

extension SpeechReader {
  func waitForTail() async {
    while voice.spoken.isEmpty && loading.last?.request.selected == nil { await Task.yield() }
  }

  var hold: ExactAudioHold? { submitted.first?.hold }
  var watching: NSObjectProtocol? { observer }
  var output: AVSpeechSynthesizer { voice }
}
