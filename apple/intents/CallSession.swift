import UIKit

@MainActor func openCallSession(_ host: AppModuleHost?) -> Bool {
  guard let host, let app = UIApplication.shared.delegate as? AppDelegate else { return false }
  // Once the first scene owns the modules, its subscription receives the push.
  guard AppModuleHost.attached(to: app) === host else { return true }
  guard let view = app.windowlessSession() else { return false }
  AppModuleHost.move(from: app, to: view)
  finishWindowlessTurn(view)
  return true
}

@MainActor func pumpWindowlessModules(_ view: SessionView) {
  view.pumpAppModules()
}

@MainActor func finishPendingModuleTurn(_ view: SessionView) -> Bool {
  guard (UIApplication.shared.delegate as? AppDelegate)?.pendingSession === view else {
    return false
  }
  finishWindowlessTurn(view)
  return true
}
