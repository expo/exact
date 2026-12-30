extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView,
      let sidebar = window.contentViewController as? MacTabSidebar
    else { fatalError("missing window or sidebar") }
    let test = SidebarChecks(window: window, host: host, sidebar: sidebar)
    let list = test.list
    window.orderFrontRegardless()
    window.layoutIfNeeded()
    func title(_ row: Int) -> String? {
      guard row < list.numberOfRows else { return nil }
      return (list.view(atColumn: 0, row: row, makeIfNecessary: true) as? NSTableCellView)?
        .textField?.stringValue
    }
    if CommandLine.arguments.contains("again") {
      expect(title(3) == "Birds", "saved disclosure")
      window.close()
      exit(0)
    }
    expect(list.numberOfRows == 3 && title(2) == "Favorites", "rows \(list.numberOfRows)")
    let group = list.item(atRow: 2)!
    expect(list.isExpandable(group) && !list.isItemExpanded(group), "initial disclosure")
    let heading = list.view(atColumn: 0, row: 2, makeIfNecessary: true)!
    let stack = heading.subviews.compactMap { $0 as? NSStackView }.first!
    let action = stack.arrangedSubviews.compactMap { $0 as? NSButton }.first!
    func hover(_ inside: Bool) {
      let event = NSEvent.enterExitEvent(
        with: inside ? .mouseEntered : .mouseExited,
        location: .zero, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
        windowNumber: window.windowNumber, context: nil, eventNumber: 1, trackingNumber: 0,
        userData: nil)!
      if inside { heading.mouseEntered(with: event) } else { heading.mouseExited(with: event) }
    }
    hover(true)
    expect(!action.isHidden && action.title == "New Deck", "missing hover action")
    hover(false)
    expect(action.isHidden, "hover action on exit")
    window.makeFirstResponder(list)
    test.down()
    expect(list.selectedRow == 1, "Review")
    test.down()
    test.key(124, NSRightArrowFunctionKey)
    expect(title(3) == "Birds", "expand")
    test.key(123, NSLeftArrowFunctionKey)
    expect(list.numberOfRows == 3, "collapse")
    test.key(124, NSRightArrowFunctionKey)
    test.down()
    expect(list.selectedRow == 3 && test.id("insert") != nil, "open Birds \(list.selectedRow)")
    test.press("insert")
    expect(title(3) == "Trees" && list.selectedRow == 4, "insert")
    test.press("rename")
    expect(title(4) == "Bird calls" && list.selectedRow == 4, "rename")
    window.makeFirstResponder(list)
    test.key(123, NSLeftArrowFunctionKey)
    test.key(36, 13, [])
    expect(test.id("cancel") != nil, "keyboard action")
    expect(test.id("count").flatMap { host.snapshot?.text($0) } == "New Deck 1", "one action")
    test.press("cancel")
    expect(title(4) == "Bird calls" && list.selectedRow == 4, "cancel")
    func mode() -> String? { test.id("mode").flatMap { host.snapshot?.text($0) } }
    func newButton() -> NSButton? {
      let cell = list.view(atColumn: 0, row: 2, makeIfNecessary: true)
      return cell?.subviews.compactMap { $0 as? NSStackView }.first?.arrangedSubviews.last
        as? NSButton
    }
    let deck = list.view(atColumn: 0, row: 4, makeIfNecessary: true)
    expect(
      deck?.accessibilityLabel() == "Open deck",
      "spoken \(String(describing: deck?.accessibilityLabel()))")
    test.press("back")
    expect(test.id("insert") == nil, "back")
    expect(list.selectedRow == 0, "back selected \(list.selectedRow)")
    expect(mode() == "groups", "geometry \(String(describing: mode()))")
    test.press("deck-42")
    expect(test.id("insert") != nil, "reopen")
    list.collapseItem(group)
    expect(list.selectedRow == 2, "hidden selected \(list.selectedRow)")
    window.makeFirstResponder(list)
    test.up()
    expect(list.selectedRow == 1, "up from Favorites")
    test.press("deck-42")
    expect(list.selectedRow == 2, "reopen hidden link")
    window.makeFirstResponder(list)
    test.key(124, NSRightArrowFunctionKey)
    expect(list.selectedRow == 4, "right from hidden link")
    test.press("lock")
    expect(newButton()?.isEnabled == false, "disabled")
    expect(sidebar.list.inert.contains(3), "inert \(sidebar.list.inert)")
    window.makeFirstResponder(list)
    test.key(123, NSLeftArrowFunctionKey)
    test.key(36, 13, [])
    expect(newButton()?.isHidden == false, "lost disabled cursor")
    test.press("lock")
    expect(newButton()?.isEnabled == true, "enabled")
    test.press("open")
    expect(macModalDialog(host) != nil, "open dialog")
    expect(newButton()?.isEnabled == false, "enabled behind dialog")
    window.makeFirstResponder(list)
    test.key(123, NSLeftArrowFunctionKey)
    test.key(123, NSLeftArrowFunctionKey)
    expect(list.isItemExpanded(group), "collapsed behind dialog")
    test.press("close")
    expect(macModalDialog(host) == nil && newButton()?.isEnabled == true, "close dialog")
    test.press("clear")
    expect(list.numberOfRows == 3, "empty")
    test.press("clear")
    expect(list.isExpandable(group), "refill")
    expect(title(4) == "Bird calls", "lost expansion")
    test.press("back")
    expect(test.id("insert") == nil && mode() == "groups", "library")
    test.press("hide")
    expect(list.numberOfRows == 2 && mode() == "flat", "remove \(String(describing: mode()))")
    window.close()
    exit(0)
  }
}
