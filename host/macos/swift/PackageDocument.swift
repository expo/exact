import AppKit
import ExactAppModules

/// AppKit shares the first controller that a process creates.
@MainActor func installMacDocuments() { _ = ExactDocumentController() }

@MainActor func installPackageCommands() {
  if let file = NSApp.mainMenu?.items.first(where: { $0.title == macMenuTitle("File") })?.submenu {
    ExactDocumentController.installPackageCommands(in: file, title: macMenuTitle)
  }
}

/// AppKit's document asks the window for edits that Swift has not seen yet.
extension SessionView: ExactDocumentEditor {
  func commitDocumentEdits() -> Bool {
    _ = finishAppFieldComposition(self)
    return commitActiveFieldDraft() && macLocalTurnsSettled(self) && macModulesSettled(self)
  }

  func newDocumentWindow() -> NSWindow? {
    guard let app = NSApp.delegate as? ExactMacAppDelegate,
      let registry = app.windowRegistryStorage as? MacWindowRegistry,
      let handle = app.appHandle
    else { return nil }
    return registry.openAuxiliaryWindow(
      planData: app.planData, url: startURL, title: macAppName,
      size: window?.contentLayoutRect.size ?? ExactWindow.openingRect.size, reuse: false,
      epoch: exact_app_auth_epoch(handle), placement: .separate)
  }

  func documentOpened() { remountMacMenus(self) }
}
