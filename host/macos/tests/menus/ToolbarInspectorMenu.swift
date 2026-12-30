extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView,
      let windows = windowRegistryStorage as? MacWindowRegistry,
      let menus = host.menuHostStorage as? MacMenuHost
    else { fatalError("missing command window") }
    window.becomeKey()
    let keys = DialogKeys(host)
    let state = keys.node("state")
    func viewMenu() -> NSMenu {
      NSApp.mainMenu!.items.first { $0.identifier?.rawValue == "View" }!.submenu!
    }
    let view = viewMenu()
    guard let item = view.item(withTitle: "Show Inspector"),
      let more = view.item(withTitle: "More"),
      let submenu = more.submenu, let child = submenu.item(withTitle: "Inspect")
    else { fatalError("missing View commands") }
    let edit = NSApp.mainMenu!.items.first { $0.identifier?.rawValue == "Edit" }!.submenu!
    let selectAll = edit.items.first { $0.action == #selector(NSText.selectAll(_:)) }!
    func pin() -> NSMenuItem { applicationDockMenu(NSApp)!.item(withTitle: "Pin Inspector")! }
    func check(_ win: NSWindow, _ shown: Bool) {
      let expected: NSControl.StateValue = shown ? .on : .off
      let menu = viewMenu().item(withTitle: item.title)!
      let command = win.toolbar!.items.first { $0.label == item.title }!
      keys.check(
        menu.isEnabled && menu.state == expected, "expected inspector shown = \(shown) in \(win)")
      keys.check(
        !shown || (command.view as? NSButton)?.state == .on, "unpressed inspector button")
      keys.check(
        command.image != nil && command.menuFormRepresentation?.title == menu.title
          && command.menuFormRepresentation?.state == expected, "wrong symbol or overflow item")
    }
    func blocked(_ reason: String) {
      let button = window.toolbar?.items.first { $0.label == item.title }
      keys.check(button?.isEnabled == false, "active toolbar button \(reason)")
      keys.check(selectAll.keyEquivalent == "a", "Select All lost Command-A \(reason)")
      keys.check(!item.isEnabled && !menus.validateMenuItem(item), "active inspector \(reason)")
      keys.check(!more.isEnabled && !menus.validateMenuItem(child), "active submenu \(reason)")
      menus.handleProjectedMenuItem(item)
      keys.check(host.snapshot?.text(state) == "Hidden", "inspector ran \(reason)")
      keys.check(!menus.dispatchShortcut(MacKeyChord.parse("Meta+I")!), "shortcut ran \(reason)")
    }
    check(window, false)
    keys.press("lock")
    blocked("while disabled")
    keys.press("lock")
    let dock = applicationDockMenu(NSApp)!
    let pinIndex = dock.indexOfItem(withTitle: "Pin Inspector")
    keys.open("options")
    blocked("behind a dialog")
    dock.performActionForItem(at: pinIndex)
    let covered = pin()
    keys.check(!covered.isEnabled, "active Dock command behind a dialog")
    keys.check(covered.state == .off, "previous Dock menu pinned the inspector behind a dialog")
    keys.close("options")
    keys.check(selectAll.keyEquivalent.isEmpty && item.keyEquivalent == "a", "lost Command-A")
    check(window, false)
    keys.check(menus.validateMenuItem(child), "unreachable Inspect submenu item")
    submenu.performActionForItem(at: submenu.index(of: child))
    keys.check(host.snapshot?.text(state) == "Shown", "submenu did not open the inspector")
    check(window, true)
    keys.send("i", .command)
    check(window, false)
    view.performActionForItem(at: view.index(of: item))
    check(window, true)
    let activeDock = applicationDockMenu(NSApp)!
    activeDock.performActionForItem(at: pinIndex)
    keys.check(pin().state == .on, "Dock did not pin the inspector")
    let inspector = window.toolbar!.items.first { $0.label == item.title }!
    (inspector.view as? NSButton)?.performClick(nil)
    check(window, true)
    keys.press("another")
    let second = { windows.findWindow(sessionId: 2, targetId: nil) }
    keys.wait("second toolbar") { second()?.toolbar?.items.count == 3 }
    let other = second()!
    window.resignKey()
    other.becomeKey()
    check(other, false)
    other.resignKey()
    window.becomeKey()
    check(window, true)
    keys.finish()
  }
}
