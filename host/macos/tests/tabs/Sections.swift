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
    window.close()
    exit(0)
  }
}
