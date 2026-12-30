import UIKit

let exact_app_modules_take = exact_origin_modules_take
let exact_app_modules_live = exact_origin_modules_live
let exact_app_modules_issuer = exact_origin_modules_issuer
let exact_app_modules_publish = exact_origin_modules_publish
let exact_app_modules_reply = exact_origin_modules_reply
let exact_app_modules_retire = exact_origin_modules_retire

// Retain the startup as well as the session. The writer wakes that same
// controller after the window takes over, even for a write already in flight.
@MainActor private final class Opening {
  let controller: OriginStartup
  var failures = [@MainActor () -> Void]()

  init(_ controller: OriginStartup) { self.controller = controller }
}

extension AppDelegate {
  fileprivate var opening: Opening? {
    get { objc_getAssociatedObject(self, openingKey) as? Opening }
    set { objc_setAssociatedObject(self, openingKey, newValue, .OBJC_ASSOCIATION_RETAIN_NONATOMIC) }
  }

  private var openingKey: UnsafeRawPointer {
    unsafeBitCast(Opening.self, to: UnsafeRawPointer.self)
  }
}

@MainActor func openCollection(_ app: AppDelegate, failed: @escaping @MainActor () -> Void) -> Bool
{
  if let opening = app.opening {
    guard !opening.controller.refused else { return false }
    if app.pendingSession == nil { opening.failures.append(failed) }
    return true
  }
  let startup = OriginStartup()
  let opening = Opening(startup)
  opening.failures.append(failed)
  app.opening = opening
  startup.begin(
    viewport: (
      UIScreen.main.bounds.size, Float(UIFont.preferredFont(forTextStyle: .body).pointSize)
    ))
  return app.opening != nil || startup.mounted != nil
}

@MainActor func openingWithoutWindow(_ startup: OriginStartup) -> Bool {
  startup.window == nil
    && (UIApplication.shared.delegate as? AppDelegate)?.opening?.controller === startup
}

@MainActor func disconnectOrigin(_ startup: OriginStartup) -> Bool {
  guard let app = UIApplication.shared.delegate as? AppDelegate,
    let opening = app.opening, opening.controller === startup
  else { return false }
  // A scene can disappear before its first layout. Keep the call's writer
  // and subscription available to the next scene.
  if app.pendingSession != nil || !opening.failures.isEmpty { return true }
  app.opening = nil
  return false
}

@MainActor func connectingOrigin(_ scene: OriginStartup) -> OriginStartup {
  guard let app = UIApplication.shared.delegate as? AppDelegate else { return scene }
  if let opening = app.opening { return opening.controller }
  app.opening = Opening(scene)
  return scene
}

@MainActor func refuseOrigin(_ startup: OriginStartup, _ message: String) {
  guard let app = UIApplication.shared.delegate as? AppDelegate,
    let opening = app.opening, opening.controller === startup
  else { return }
  NSLog("Cannot open collection session. %@", message)
  opening.failures.forEach { $0() }
  opening.failures.removeAll()
  if startup.window == nil { app.opening = nil }
}

@MainActor func prepareOrigin(_ startup: OriginStartup, _ host: SessionView) -> Bool {
  guard let app = UIApplication.shared.delegate as? AppDelegate else { return false }
  if openingWithoutWindow(startup) {
    guard app.openPending(host) != nil else {
      refuseOrigin(startup, "The root could not open.")
      return false
    }
    finishWindowlessTurn(host)
  } else {
    adoptLaunchedModules(startup, host)
    app.opening = nil
  }
  app.opening?.failures.removeAll()
  return true
}

@MainActor func adoptOrigin(_ startup: OriginStartup, _ host: SessionView, _ area: CGRect) -> Bool {
  guard startup.window != nil, let app = UIApplication.shared.delegate as? AppDelegate,
    app.pendingSession === host
  else { return false }
  app.opening = nil
  _ = adoptPendingSession(app, area)
  startup.view.addSubview(host)
  return true
}
