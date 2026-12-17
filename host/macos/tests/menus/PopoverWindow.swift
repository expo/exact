extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let host = sessionView, let window else { fatalError("missing primary window") }
    func until(_ label: String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(10)
      while !ready() {
        guard Date() < deadline else { fatalError("waiting for \(label)") }
        RunLoop.main.run(mode: .default, before: deadline)
      }
    }
    func find(_ name: String) -> UInt32 {
      guard let id = host.testIds.first(where: { $0.value == name })?.key else { fatalError(name) }
      return id
    }
    until("accessory launch") { host.firstFrameTime != nil && hasMacStatusItems(host) }
    guard let menus = host.menuHostStorage as? MacMenuHost,
      let status = menus.statusStorage as? MacStatusItems,
      let item = status.items[find("tray")], item.menu == nil, let button = item.button,
      let content = host.views[find("panel")],
      let dialogs = host.dialogHostStorage as? MacDialogHost
    else { fatalError("missing status popover") }
    // AppKit can report a visible status window before giving it a frame.
    until("status button layout") {
      guard let frame = button.window?.frame else { return false }
      return button.window?.isVisible == true && !frame.isEmpty && !button.visibleRect.isEmpty
    }
    precondition(!window.isVisible)
    button.performClick(nil)
    precondition(dialogs.openDialogIds.contains(find("panel")), "popover command failed")
    until("popover on the status button") { content.window?.isVisible == true }
    guard let panel = content.window, let anchor = button.window, panel !== window,
      !window.isVisible, panel.frame.minX <= anchor.frame.midX,
      panel.frame.maxX >= anchor.frame.midX
    else { fatalError("popover missed the status button") }
    dialogs.dismissDialog(find("panel"), notifyClose: true)
    precondition(content.window === window && content.isHidden)
    showMacWindow(window)
    until("visible primary window") { window.isVisible }
    let ordinary = find("ordinary")
    precondition(host.performAccessiblePress(ordinary))
    until("ordinary popover") { content.window?.isVisible == true && content.window !== window }
    guard let view = host.views[ordinary], let frame = content.window?.frame else {
      fatalError("missing ordinary anchor")
    }
    let rect = window.convertToScreen(view.convert(view.bounds, to: nil))
    precondition(frame.minX <= rect.midX && frame.maxX >= rect.midX)
    dialogs.dismissDialog(find("panel"), notifyClose: true)
  }
}
