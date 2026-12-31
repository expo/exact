import AVFAudio
import CallKit
import ExactAppModules
import ExactModules
import Foundation
import PushKit

@MainActor public protocol ExactCallAudio: AnyObject {
  func callAudio(_ session: AVAudioSession, active: Bool)
}

@MainActor public func configureCallReceiver(
  _ module: ExactModule, open: @escaping @MainActor (@escaping @MainActor () -> Void) -> Bool,
  audio: @escaping @MainActor (AVAudioSession, Bool) -> Void
) {
  let receiver = (module as? ExactCallsModule)?.receiver
  receiver?.open = open
  receiver?.audio = audio
}

/// The launch module owns PushKit. A mounted login borrows its reader only
/// until the account origin replaces that view.
@MainActor public func requireCallRegistration(_ module: ExactModule) {
  (module as? ExactCallsModule)?.receiver?.account = CallAccount()
}

@MainActor public func bindCallRegistration(
  _ module: ExactModule, reader: ExactModule?, registration: String?,
  current: @escaping @MainActor () -> String
) {
  guard let receiver = (module as? ExactCallsModule)?.receiver else { return }
  receiver.account?.reader?.destroy()
  receiver.bind(registration, current)
  if let registration, !registration.isEmpty, let reader = reader as? ExactCallsModule {
    receiver.account?.reader = reader
    reader.borrow(receiver)
  }
}

@MainActor private final class CallAccount {
  weak var reader: ExactCallsModule?
  var registration: String?
  var current: @MainActor () -> String = { "" }
  var token: String?
  var reporting = Set<UUID>()
  var reports = [UUID: @MainActor (String) -> Void]()
  var audio: AVAudioSession?
}

final class ExactCallsModule: ExactModule {
  private var borrowed = false
  fileprivate func borrow(_ receiver: CallReceiver) {
    borrowed = true
    self.receiver = receiver
  }

  private(set) var receiver: CallReceiver?

  func launch() {
    if receiver == nil { receiver = CallReceiver() }
  }

  func callEvents(context: CallContext) -> AsyncThrowingStream<CallEvent, Error> {
    guard let receiver, let reader = receiver.subscribe() else {
      let reason = "Only one window can read callEvents."
      NSLog("callEvents busy. %@", reason)
      return AsyncThrowingStream(unfolding: { throw ModuleCallError.busy(resource: reason) })
    }
    return AsyncThrowingStream(unfolding: {
      try await receiver.next(reader)
    })
  }

  override func destroy() {
    if !borrowed { receiver?.stop() }
    receiver = nil
  }
}

@MainActor
final class CallReceiver: NSObject, @preconcurrency PKPushRegistryDelegate,
  @preconcurrency CXProviderDelegate
{
  let registry = PKPushRegistry(queue: .main)
  let provider: CXProvider
  fileprivate var open: (@MainActor (@escaping @MainActor () -> Void) -> Bool)?
  fileprivate var audio: (@MainActor (AVAudioSession, Bool) -> Void)?
  fileprivate var account: CallAccount?
  private var live = true
  private var calls = [UUID: CallEvent]()
  private var answered = Set<UUID>()
  private var pending = [CallEvent]()
  private var waiting: CheckedContinuation<Void, Never>?

  override init() {
    let config = CXProviderConfiguration()
    config.supportsVideo = true
    config.maximumCallGroups = 2
    provider = CXProvider(configuration: config)
    super.init()
    provider.setDelegate(self, queue: .main)
    registry.delegate = self
    registry.desiredPushTypes = [.voIP]
  }

  func stop() {
    live = false
    open = nil
    audio = nil
    registry.desiredPushTypes = []
    provider.invalidate()
    wake()
  }

  private func wake() {
    waiting?.resume()
    waiting = nil
  }

  final class Reader: Sendable {}
  private weak var owner: Reader?

  func subscribe() -> Reader? {
    guard owner == nil else { return nil }
    let reader = Reader()
    owner = reader
    return reader
  }

  func next(_ reader: Reader) async throws -> CallEvent? {
    guard owner === reader else { throw CancellationError() }
    defer { if Task.isCancelled && owner === reader { owner = nil } }
    while pending.isEmpty && live && owner === reader {
      guard waiting == nil else { throw ModuleCallError.busy(resource: "callEvents") }
      try Task.checkCancellation()
      await withTaskCancellationHandler {
        await withCheckedContinuation { waiting = $0 }
      } onCancel: {
        Task { @MainActor in
          if self.owner === reader { self.wake() }
        }
      }
    }
    try Task.checkCancellation()
    guard owner === reader else { throw CancellationError() }
    return live ? pending.removeFirst() : nil
  }

  // Reserve answer and end when admitting a call. An answered call needs only end.
  private var available: Int {
    32 - pending.count - 2 * calls.count + answered.count
  }

  fileprivate func bind(_ registration: String?, _ current: @escaping @MainActor () -> String) {
    guard let account else { return }
    // Only the initial mount can inherit calls received during restoration.
    let restoring = account.registration == nil
    owner = nil
    wake()
    account.registration = registration
    account.current = current
    let restored = restoring && registration == current() ? registration ?? "" : ""
    for decide in Array(account.reports.values) { decide(restored) }
    // A user may have declined before the partition opened.
    account.reports = account.reports.filter { calls[$0.key] != nil }
    if !restoring { pending.removeAll() }
    if restored.isEmpty || answered.isEmpty { account.audio = nil }
    if let session = account.audio { audio?(session, true) }
    if let value = account.token { token(value) }
  }

  private func token(_ value: String) {
    guard live else { return }
    if let account {
      account.token = value
      guard let login = account.registration, !login.isEmpty else { return }
    }
    if available == 0, let last = pending.lastIndex(where: { $0.kind == "token" }) {
      pending.remove(at: last)
    }
    pending.append(
      CallEvent(
        kind: "token", id: "", displayName: "", video: false, token: value,
        registration: account?.registration ?? ""))
    wake()
  }

  func pushRegistry(
    _ registry: PKPushRegistry, didUpdate credentials: PKPushCredentials, for type: PKPushType
  ) {
    token(credentials.token.map { String(format: "%02x", $0) }.joined())
  }

  func pushRegistry(_ registry: PKPushRegistry, didInvalidatePushTokenFor type: PKPushType) {
    token("")
  }

  func pushRegistry(
    _ registry: PKPushRegistry, didReceiveIncomingPushWith payload: PKPushPayload,
    for type: PKPushType, completion: @escaping () -> Void
  ) {
    let update = CXCallUpdate()
    let fields = payload.dictionaryPayload["exact-call"] as? [String: Any]
    var uuid = UUID()
    // Leave space for the first token even when calls arrive before registration.
    let slots = pending.contains { $0.kind == "token" } ? 3 : 4
    if live, available >= slots, let id = fields?["id"] as? String, let key = UUID(uuidString: id),
      calls[key] == nil, account?.reporting.contains(key) != true,
      !pending.contains(where: { UUID(uuidString: $0.id) == key }),
      let name = fields?["displayName"] as? String,
      !name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
      let video = fields?["video"] as? NSNumber, CFGetTypeID(video) == CFBooleanGetTypeID()
    {
      uuid = key
      if account == nil { describe(update, name, video.boolValue) }
      let call = CallEvent(
        kind: "incoming", id: id, displayName: name, video: video.boolValue, token: "",
        registration: account == nil ? "" : fields?["registration"] as? String ?? "")
      calls[key] = call
    }
    if calls[uuid] == nil || account != nil {
      update.remoteHandle = CXHandle(type: .generic, value: "Unknown")
    }
    report(uuid, update, completion)
  }

  private func describe(_ update: CXCallUpdate, _ name: String, _ video: Bool) {
    update.localizedCallerName = name
    update.remoteHandle = CXHandle(type: .generic, value: name)
    update.hasVideo = video
  }

  private func report(_ id: UUID, _ update: CXCallUpdate, _ completion: @escaping () -> Void) {
    let call = calls[id]
    // CallKit can complete on another queue. Decide the outcome on this actor before
    // the completion returns here, even if the provider calls back synchronously.
    @MainActor final class Report {
      var delivered = false
      var accepted = false
      var matched = false
    }
    let report = Report()
    if call != nil { account?.reporting.insert(id) }
    let reveal: @MainActor () -> Void = { [weak self] in
      guard let self, report.accepted, report.matched, let account, let call,
        calls[id]?.registration == call.registration
      else { return }
      guard account.current() == call.registration else {
        account.reports[id]?("")
        return
      }
      let details = CXCallUpdate()
      describe(details, call.displayName, call.video)
      provider.reportCall(with: id, updated: details)
    }
    let finish: @MainActor @Sendable (Bool) -> Void = { [self] rejected in
      account?.reporting.remove(id)
      report.accepted = !rejected
      if report.delivered {
        if rejected { end(id) } else { reveal() }
      } else if !rejected {
        provider.reportCall(with: id, endedAt: nil, reason: .failed)
      }
      completion()
    }
    provider.reportNewIncomingCall(with: id, update: update) { error in
      Task { @MainActor in finish(error != nil) }
    }
    guard let call else { return }
    // The collection writer can refuse the open on either side of CallKit's reply.
    let failed: @MainActor () -> Void = { [weak self] in
      guard let self, report.delivered else { return }
      report.delivered = false
      account?.reports[id] = nil
      pending.removeAll { $0.id == call.id }
      answered.remove(id)
      if calls.removeValue(forKey: id) != nil && report.accepted {
        provider.reportCall(with: id, endedAt: nil, reason: .failed)
      }
    }
    if let account {
      guard !call.registration.isEmpty, account.registration != "" else {
        calls.removeValue(forKey: id)
        return
      }
    }
    guard open?(failed) != false else {
      NSLog("Cannot open the app session for an incoming call. Ending the call.")
      calls.removeValue(forKey: id)
      return
    }
    report.delivered = true
    pending.append(call)
    if let account {
      let decide: @MainActor (String) -> Void = { registration in
        guard !registration.isEmpty, registration == call.registration else { return failed() }
        report.matched = true
        reveal()
      }
      account.reports[id] = decide
      if let login = account.registration {
        decide(account.current() == login ? login : "")
      }
    }
    wake()
  }

  func provider(_ provider: CXProvider, didActivate audioSession: AVAudioSession) {
    if let account {
      guard !answered.isEmpty else { return }
      account.audio = audioSession
      guard let login = account.registration, !login.isEmpty, login == account.current() else {
        return
      }
    }
    audio?(audioSession, true)
  }

  func provider(_ provider: CXProvider, didDeactivate audioSession: AVAudioSession) {
    if let account {
      guard account.audio != nil else { return }
      account.audio = nil
      guard let login = account.registration, !login.isEmpty, login == account.current() else {
        return
      }
    }
    audio?(audioSession, false)
  }

  private func emit(_ kind: String, _ call: CallEvent) {
    pending.append(
      CallEvent(
        kind: kind, id: call.id, displayName: call.displayName, video: call.video, token: "",
        registration: call.registration))
    wake()
  }

  func provider(_ provider: CXProvider, perform action: CXAnswerCallAction) {
    let id = action.callUUID
    guard live, let call = calls[id], answered.insert(id).inserted else { return action.fail() }
    emit("answer", call)
    action.fulfill()
  }

  func provider(_ provider: CXProvider, perform action: CXEndCallAction) {
    let id = action.callUUID
    guard live, calls[id] != nil else { return action.fail() }
    end(id, declined: !answered.contains(id))
    action.fulfill()
  }

  private func end(_ id: UUID, declined: Bool = false) {
    guard let call = calls.removeValue(forKey: id) else { return }
    if account?.registration != nil { account?.reports[id] = nil }
    answered.remove(id)
    emit(declined ? "decline" : "end", call)
  }

  func providerDidReset(_ provider: CXProvider) {
    for id in calls.keys { end(id) }
  }
}
