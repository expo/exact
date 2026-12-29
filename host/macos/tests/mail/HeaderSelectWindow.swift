extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView, macCoreOffMain == expectsWorker else {
      fatalError("missing window or wrong owner")
    }
    func item() -> NSToolbarItem? {
      window.toolbar?.items.first { $0.view is NSPopUpButton }
    }
    func button() -> NSPopUpButton? { item()?.view as? NSPopUpButton }
    func wait(_ step: String, until ready: () -> Bool) {
      let end = Date().addingTimeInterval(10)
      while !ready() {
        if Date() > end {
          fatalError("\(step), toolbar \(window.toolbar?.items.map(\.label) ?? [])")
        }
        RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
    }
    wait("select") { button()?.window === window }
    guard let popup = button(), popup.titleOfSelectedItem == "System",
      popup.accessibilityLabel() == "Appearance", popup.item(at: 1)?.isEnabled == false,
      let mode = host.testIds.first(where: { $0.value == "mode" })?.key,
      let clear = host.testIds.first(where: { $0.value == "clear" })?.key,
      let reset = host.testIds.first(where: { $0.value == "reset" })?.key
    else { fatalError("initial option, name or disabled state") }
    popup.selectItem(at: 3)
    guard popup.sendAction(popup.action, to: popup.target), popup.titleOfSelectedItem == "System"
    else { fatalError("declined pick changed the selection") }
    popup.selectItem(at: 2)
    guard popup.sendAction(popup.action, to: popup.target) else { fatalError("choose Dark") }
    wait("change") {
      host.snapshot?.text(mode) == "dark" && button()?.titleOfSelectedItem == "Dark"
    }
    guard button()?.accessibilityLabel() == "Theme", item()?.label == "Theme",
      item()?.toolTip == "Theme", item()?.menuFormRepresentation?.title == "Theme"
    else { fatalError("renamed select") }
    guard host.performAccessiblePress(reset) else { fatalError("press Reset") }
    wait("external write") {
      button()?.titleOfSelectedItem == "System" && button()?.isEnabled == true
    }
    guard host.performAccessiblePress(clear) else { fatalError("clear") }
    wait("empty") { button()?.numberOfItems == 0 }
    guard button()?.isEnabled == false else { fatalError("empty pop-up enabled") }
    guard host.performAccessiblePress(clear) else { fatalError("restore") }
    wait("restored") { button()?.numberOfItems == 4 && button()?.isEnabled == true }
    window.setContentSize(NSSize(width: 130, height: 400))
    wait("overflow") { item().map { window.toolbar?.visibleItems?.contains($0) == false } == true }
    guard let menu = item()?.menuFormRepresentation?.submenu,
      menu.items.map(\.title) == ["System", "Light", "Dark", "Keep"],
      menu.item(at: 0)?.state == .on, menu.item(at: 1)?.isEnabled == false
    else { fatalError("overflow lost the choices") }
    menu.performActionForItem(at: 2)
    wait("overflow pick") {
      host.snapshot?.text(mode) == "dark"
        && item()?.menuFormRepresentation?.submenu?.item(at: 2)?.state == .on
    }
    guard host.performAccessiblePress(reset) else { fatalError("reset in overflow") }
    wait("reset in overflow") { button()?.titleOfSelectedItem == "System" }
    guard host.performAccessiblePress(reset) else { fatalError("disable select") }
    wait("disabled") {
      button()?.isEnabled == false
        && item()?.menuFormRepresentation?.submenu?.items.allSatisfy { !$0.isEnabled } == true
    }
  }
}
