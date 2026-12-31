import UIKit

typealias Raw = UnsafeMutableRawPointer
func exact_session_free(_: Raw) {}
@_cdecl("exact_account_origin_login") func login(_: Raw) -> UInt32 { 2 }
func accountOriginRecord() -> String { "" }
func accountOriginAuthorize(_: SessionView, _: String, _: String, _: (Int32, String?) -> Void) {}

@MainActor final class UIApplication {
  static let shared = UIApplication()
  let delegate: Any = AppDelegate()
  let launch = AppModuleHost()
  let reader = AppModuleHost()
  enum State { case active, background }
  let applicationState = State.background
  static let protectedDataDidBecomeAvailableNotification = Notification.Name("unlock")
  static let didBecomeActiveNotification = Notification.Name("active")

  var begins = 0
  var mount: UInt64 = 0
  var refusal: String?
  var busy = false
}

extension AccountOriginEntries {
  @MainActor static func linked(
    record: String, support: String, appId: String, viewport: (Float, Float, Float),
    measure: @escaping ExactMeasure
  ) -> Self {
    let app = UIApplication.shared
    return AccountOriginEntries(
      begin: { host, _ in
        app.begins += 1
        host.release!(host.context)
        return Raw(bitPattern: 1)!
      }, pump: { _ in false }, mount: { _ in app.mount }, view: { _ in Raw(bitPattern: 2) },
      refused: { _ in app.refusal }, protectedData: { _ in }, deadline: { _ in .max },
      free: { _ in }, authorized: { _, _, _, _ in }, answered: { _, _, _, _ in }, bodyCeiling: 64)
  }
}

@MainActor func exact_account_view_registration(
  _ raw: Raw, _ size: UnsafeMutablePointer<Int>
) -> UnsafePointer<UInt8>? {
  guard !UIApplication.shared.busy else { return nil }
  let key: StaticString = "login"
  size.pointee = key.utf8CodeUnitCount
  return key.utf8Start
}

@MainActor final class AppModuleHost {
  let calls = ExactCallsModule()
  static func attached(to: AppDelegate) -> AppModuleHost? { UIApplication.shared.launch }
  static func owned(by: SessionView) -> AppModuleHost { UIApplication.shared.reader }
  func module(_ type: ExactModule.Type) -> ExactModule? { calls }
}
func ExactCallsProvider() -> ExactModule.Type { ExactCallsModule.self }
extension SessionView {
  func pumpAppModules() {}
}

@main struct AccountCalls {
  @MainActor static func main() async throws {
    let app = UIApplication.shared
    DispatchQueue.main.asyncAfter(deadline: .now() + 15) { exit(10) }
    setenv("ActivePrewarm", "1", 1)
    let module = app.launch.calls
    module.launch()
    requireCallRegistration(module)
    configureCallReceiver(
      module, open: { openCallSession(app.launch, failed: $0) }, audio: { _, _ in })
    let receiver = module.receiver!
    let kit = receiver.provider
    let scene = unsafeBitCast(NSObject(), to: UIScene.self)
    func push() async -> UUID {
      let id = UUID()
      await withCheckedContinuation { done in
        receiver.registry.send([
          "id": id.uuidString, "displayName": "Desk", "video": true, "registration": "login",
        ]) { done.resume() }
        let report = kit.reports.last!
        precondition(report.0 == id && report.1.localizedCallerName == nil && !report.1.hasVideo)
        report.2(nil)
      }
      return id
    }

    // A scene can arrive before layout, and the open can fail after CallKit accepts.
    let first = connectingAccount(AccountOriginStartup())
    first.begin(.zero)
    guard app.begins == 0 else { exit(1) }
    let rejected = await push()
    guard app.begins == 1 && kit.ended.isEmpty else { exit(2) }
    app.refusal = "cannot open"
    first.host!.pump()
    guard kit.ended == [rejected] && kit.updates.isEmpty else { exit(3) }
    first.sceneDidDisconnect(scene)

    // A cold push opens its own origin. The first scene adopts it without another read.
    app.refusal = nil
    let call = await push()
    let sceneDelegate = AccountOriginStartup()
    let startup = connectingAccount(sceneDelegate)
    guard startup !== sceneDelegate && startup !== first && app.begins == 2 else { exit(4) }
    receiver.provider(kit, perform: CXAnswerCallAction(call))
    app.busy = true
    app.mount = 1
    startup.host!.pump()
    guard kit.ended == [rejected] && kit.updates.isEmpty else { exit(5) }
    startup.host!.pump()
    guard kit.ended == [rejected] && app.reader.calls.receiver == nil else { exit(5) }
    app.busy = false
    startup.host!.pump()
    guard kit.updates.map({ $0.0 }) == [call], accountCallHost(app.launch) === app.reader,
      app.reader.calls.receiver === receiver
    else { exit(6) }
    var stream = app.reader.calls.callEvents(context: CallContext()).makeAsyncIterator()
    for kind in ["incoming", "answer"] {
      let event = try await stream.next()
      guard event?.kind == kind && event?.id == call.uuidString else { exit(7) }
    }
    let following = await push()
    guard kit.updates.map({ $0.0 }) == [call, following] else { exit(8) }
    startup.sceneDidDisconnect(scene)
    guard kit.ended.count == 3 && Set(kit.ended) == [rejected, call, following],
      accountCallHost(app.launch) == nil && app.reader.calls.receiver == nil
    else { exit(9) }
    // A sign-out before the retry discards the answer, even if the next view
    // presents the same registration.
    app.mount = 0
    let pending = await push()
    receiver.provider(kit, perform: CXAnswerCallAction(pending))
    let next = connectingAccount(AccountOriginStartup())
    app.busy = true
    app.mount = 2
    next.host!.pump()
    app.mount = 0
    next.host!.pump()
    app.busy = false
    app.mount = 3
    next.host!.pump()
    next.host!.pump()
    guard kit.ended.last == pending && kit.updates.count == 2 else { exit(11) }
    next.sceneDidDisconnect(scene)
    print("Account calls passed")
  }
}
