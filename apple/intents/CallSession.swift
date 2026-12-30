import UIKit

private func defersAppSession<T>(_: T.Type) -> Bool { false }

@MainActor private func openCollection<T>(_ app: T, failed: @escaping @MainActor () -> Void) -> Bool
{
  true
}

@MainActor func openCallSession(
  _ host: AppModuleHost?, failed: @escaping @MainActor () -> Void = {}
) -> Bool {
  guard let host, let app = UIApplication.shared.delegate as? AppDelegate else { return false }
  // A pending session or the first scene may already own the subscription.
  guard AppModuleHost.attached(to: app) === host else { return true }
  #if !CANVAS
    if defersAppSession(SessionView.self) { return openCollection(app, failed: failed) }
    guard let view = app.windowlessSession() else { return false }
    finishWindowlessTurn(view)
  #endif
  return true
}

@MainActor func pumpWindowlessModules(_ view: SessionView) {
  // An App Intent can start the same session before the first call arrives.
  if let app = UIApplication.shared.delegate {
    AppModuleHost.move(from: app, to: view)
  }
  view.pumpAppModules()
}

@MainActor func finishPendingModuleTurn(_ view: SessionView) -> Bool {
  guard (UIApplication.shared.delegate as? AppDelegate)?.pendingSession === view else {
    return false
  }
  finishWindowlessTurn(view)
  return true
}
