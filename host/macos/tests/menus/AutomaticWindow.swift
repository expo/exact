@MainActor func exerciseAutomatic(_ app: ExactMacAppDelegate, _ window: ExactWindow) {
  guard let registry = app.windowRegistryStorage as? MacWindowRegistry else {
    fatalError("missing registry")
  }
  func until(_ ready: () -> Bool) {
    let deadline = Date().addingTimeInterval(10)
    while !ready() {
      guard Date() < deadline else { fatalError("window policy transition") }
      RunLoop.main.run(mode: .default, before: deadline)
    }
  }
  window.miniaturize(nil)
  until { window.isMiniaturized }
  precondition(NSApp.activationPolicy() == .regular)
  window.deminiaturize(nil)
  until { !window.isMiniaturized }
  let settings = registry.openAuxiliaryWindow(
    planData: app.planData, url: "/settings", title: "Settings",
    size: NSSize(width: 400, height: 300),
    targetId: "exact:window:settings", reuse: false, epoch: exact_app_auth_epoch(app.appHandle))
  window.performClose(nil)
  precondition(NSApp.activationPolicy() == .regular && settings.isVisible)
  let panel = NSPanel(
    contentRect: NSRect(x: 0, y: 0, width: 100, height: 100),
    styleMask: [.nonactivatingPanel], backing: .buffered, defer: false)
  panel.orderFront(nil)
  settings.close()
  until { NSApp.activationPolicy() == .accessory }
  precondition(panel.isVisible && !window.isVisible && NSApp.keyWindow !== panel)
  panel.orderOut(nil)
}
