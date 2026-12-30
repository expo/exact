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
    func press(_ name: String) {
      guard let id = host.testIds.first(where: { $0.value == name })?.key,
        host.performAccessiblePress(id)
      else { fatalError("press \(name)") }
    }
    wait("select") { button()?.window === window }
    guard let popup = button(), popup.titleOfSelectedItem == "System",
      popup.accessibilityLabel() == "Appearance", popup.item(at: 1)?.isEnabled == false,
      let mode = host.testIds.first(where: { $0.value == "mode" })?.key
    else { fatalError("initial option, name or disabled state") }
    popup.selectItem(at: 3)
    guard popup.sendAction(popup.action, to: popup.target), popup.titleOfSelectedItem == "System"
    else { fatalError("declined pick changed the selection") }
    popup.selectItem(at: 2)
    guard popup.sendAction(popup.action, to: popup.target) else { fatalError("choose Dark") }
    wait("change") {
      host.snapshot?.text(mode) == "dark" && button()?.titleOfSelectedItem == "Dark"
    }
    press("rename")
    wait("name only") { button()?.accessibilityLabel() == "Theme" }
    guard button()?.accessibilityIdentifier() == "theme" else { fatalError("stale test ID") }
    guard item()?.label == "Theme",
      item()?.toolTip == "Theme", item()?.menuFormRepresentation?.title == "Theme"
    else { fatalError("renamed select") }
    press("reset")
    wait("external write") {
      button()?.titleOfSelectedItem == "System" && button()?.isEnabled == true
    }
    press("clear")
    wait("empty") { button()?.numberOfItems == 0 }
    guard button()?.isEnabled == false else { fatalError("empty pop-up enabled") }
    press("clear")
    wait("restored") { button()?.numberOfItems == 4 && button()?.isEnabled == true }
    press("hold")
    wait("inert header") { button()?.isEnabled == false }
    press("hold")
    wait("active header") { button()?.isEnabled == true }
    press("settings")
    wait("sheet") {
      host.routeSheets.front?.sheetParent === window && !host.routeSheets.transitioning
    }
    press("dark")
    wait("sheet edit") { host.snapshot?.text(mode) == "dark" }
    guard button()?.titleOfSelectedItem == "Dark",
      item()?.menuFormRepresentation?.submenu?.item(at: 2)?.state == .on
    else { fatalError("stale choice behind sheet") }
    press("done")
    wait("sheet closed") { host.routeSheets.front == nil && !host.routeSheets.transitioning }
    press("reset")
    wait("reset from sheet") { button()?.titleOfSelectedItem == "System" }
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
    press("reset")
    wait("reset in overflow") { button()?.titleOfSelectedItem == "System" }
    press("reset")
    wait("disabled") {
      button()?.isEnabled == false
        && item()?.menuFormRepresentation?.submenu?.items.allSatisfy { !$0.isEnabled } == true
    }
  }
}
