import ExactCalls
import UIKit

let exact_app_modules_take = exact_origin_modules_take
let exact_app_modules_live = exact_origin_modules_live
let exact_app_modules_issuer = exact_origin_modules_issuer
let exact_app_modules_publish = exact_origin_modules_publish
let exact_app_modules_reply = exact_origin_modules_reply
let exact_app_modules_retire = exact_origin_modules_retire

// The app owns PushKit. A single scene and a background push join the same
// account origin, regardless of which UIKit delivers first.
extension AppDelegate {
  fileprivate var callStartup: AccountOriginStartup? {
    get { objc_getAssociatedObject(self, callKey) as? AccountOriginStartup }
    set { objc_setAssociatedObject(self, callKey, newValue, .OBJC_ASSOCIATION_RETAIN_NONATOMIC) }
  }

  private var callKey: UnsafeRawPointer {
    unsafeBitCast(AccountOriginStartup.self, to: UnsafeRawPointer.self)
  }
}

@MainActor func connectingAccount(_ scene: AccountOriginStartup) -> AccountOriginStartup {
  guard let app = UIApplication.shared.delegate as? AppDelegate else { return scene }
  if let startup = app.callStartup { return startup }
  app.callStartup = scene
  return scene
}

// A synchronous refusal returns false. A later refusal goes through show(_:),
// which unbinds the reader and fails every report waiting for this login.
@MainActor func openCallSession(_ host: AppModuleHost?, failed _: @escaping @MainActor () -> Void)
  -> Bool
{
  guard let app = UIApplication.shared.delegate as? AppDelegate, let host,
    AppModuleHost.attached(to: app) === host
  else { return false }
  let startup = app.callStartup ?? connectingAccount(AccountOriginStartup())
  startup.begin(UIScreen.main.bounds)
  guard let origin = startup.host else { return false }
  origin.beginForCall()
  return origin.refusal == nil
}

@MainActor func accountCallHost(_ launch: AppModuleHost?) -> AppModuleHost? {
  guard let app = UIApplication.shared.delegate as? AppDelegate,
    AppModuleHost.attached(to: app) === launch, let view = app.callStartup?.mounted
  else { return nil }
  return AppModuleHost.owned(by: view)
}

@MainActor func mountCallReader(_ startup: AccountOriginStartup, _ view: SessionView?) {
  guard let app = UIApplication.shared.delegate as? AppDelegate, app.callStartup === startup,
    let launch = AppModuleHost.attached(to: app)?.module(ExactCallsProvider())
  else { return }
  let current: @MainActor () -> String? = { [weak view] in
    guard let raw = view?.session else { return "" }
    var size = 0
    guard let bytes = exact_account_view_registration(raw, &size) else { return nil }
    return String(decoding: UnsafeBufferPointer(start: bytes, count: size), as: UTF8.self)
  }
  guard let registration = current() else {
    // The door withholds module starts while the lease is busy. Retry before
    // draining them on the next pump, only for the same mounted view.
    guard let host = startup.host else { return }
    let update = host.onUpdate
    host.onUpdate = { [weak host, weak startup, weak view] in
      host?.onUpdate = update
      if let startup, let view, startup.mounted === view, host?.refusal == nil {
        mountCallReader(startup, view)
      }
      update()
    }
    return
  }
  let reader = view.flatMap { AppModuleHost.owned(by: $0).module(ExactCallsProvider()) }
  bindCallRegistration(
    launch, reader: reader, registration: registration, current: { current() ?? "" })
}

@MainActor func disconnectCalls(_ startup: AccountOriginStartup) {
  guard let app = UIApplication.shared.delegate as? AppDelegate, app.callStartup === startup else {
    return
  }
  if let launch = AppModuleHost.attached(to: app)?.module(ExactCallsProvider()) {
    bindCallRegistration(launch, reader: nil, registration: nil, current: { "" })
  }
  app.callStartup = nil
}

@MainActor func pumpAccountModules(_ view: SessionView?) {
  view?.pumpAppModules()
}
