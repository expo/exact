extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView, let menus = host.menuHostStorage as? MacMenuHost,
      let status = menus.statusStorage as? MacStatusItems,
      let count = host.testIds.first(where: { $0.value == "resets" })?.key,
      let article = host.testIds.first(where: { $0.value == "article" })?.key
    else { fatalError("missing menu owners") }
    func reset(_ menu: NSMenu?, _ total: Int) {
      guard let menu,
        menu.items.map(\.title) == ["Text size", "Blocked", "Empty", "Inert", "Done"],
        menu.items[0].isEnabled, let group = menu.items[0].submenu,
        group.items.map(\.title) == ["Smaller", "Reset", "Larger"],
        group.items.map(\.isEnabled) == [false, true, true]
      else { fatalError("expected Text size submenu in \(String(describing: menu?.items))") }
      for name in ["Blocked", "Empty", "Inert"] {
        guard let disabled = menu.item(withTitle: name), !disabled.isEnabled,
          disabled.submenu?.items.first?.isEnabled == false
        else { fatalError("expected disabled \(name) submenu") }
      }
      group.performActionForItem(at: 1)
      guard host.snapshot?.text(count) == String(total) else { fatalError("reset \(total)") }
    }
    let first = status.items.values.first?.menu
    reset(first, 1)
    window.becomeKey()
    guard host.triggerContextMenu(for: article, at: .zero) else { fatalError("context menu") }
    reset(menus.activeContextMenu, 2)
    let reading = NSApp.mainMenu?.item(withTitle: "Reading")?.submenu
    reset(reading?.item(withTitle: "Format")?.submenu, 3)
    for menu in [status.items.values.first?.menu, reading?.item(withTitle: "Format")?.submenu] {
      guard let group = menu?.item(withTitle: "Text size"), !group.isEnabled,
        group.submenu?.items.map(\.isEnabled) == [false, false, false]
      else { fatalError("group still active after disabling its last action") }
    }
    guard let ungroup = host.testIds.first(where: { $0.value == "ungroup" })?.key,
      host.performAccessiblePress(ungroup),
      status.items.values.first?.menu?.item(withTitle: "Text size") == nil
    else { fatalError("stale group") }
    first?.item(withTitle: "Text size")?.submenu?.performActionForItem(at: 1)
    guard host.snapshot?.text(count) == "3" else { fatalError("old group dispatched") }
  }
}
