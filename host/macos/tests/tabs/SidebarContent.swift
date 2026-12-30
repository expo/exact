extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView,
      let sidebar = window.contentViewController as? MacTabSidebar
    else { fatalError("missing sidebar") }
    let test = SidebarChecks(window: window, host: host, sidebar: sidebar)
    let list = test.list
    let edge = sidebar.splitViewItems[0]
    edge.isCollapsed = false
    window.layoutIfNeeded()
    expect(!window.isVisible && list.numberOfRows >= 44, "offscreen decks \(list.numberOfRows)")
    let profile = test.view("profile")!
    let footer = test.view("sync")!
    let account = test.view("account")!
    let clip = list.enclosingScrollView!.contentView
    func frame(_ view: NSView) -> NSRect { view.convert(view.bounds, to: nil) }
    expect(
      profile.window === window && frame(clip).intersects(frame(profile))
        && !profile.isDescendant(of: host),
      "profile")
    expect(
      abs(frame(footer).width - clip.bounds.width) < 1,
      "footer width \(frame(footer)) clip \(clip.bounds)")
    window.layoutIfNeeded()
    let pinned = frame(account)
    footer.scrollToVisible(footer.bounds)
    let last = list.convert(list.rect(ofRow: list.numberOfRows - 1), to: nil)
    expect(
      !frame(clip).intersects(frame(profile)) && frame(account) == pinned && !pinned.isEmpty, "pin")
    expect(
      last.minY >= frame(footer).maxY && frame(footer).minY >= pinned.maxY
        && frame(clip).contains(frame(footer)) && frame(clip).contains(last),
      "last \(last) footer \(frame(footer)) account \(pinned)")
    func containsAccount(_ element: Any) -> Bool {
      guard let item = element as? NSAccessibilityProtocol else { return false }
      return item.accessibilityLabel() == "Account"
        || (item.accessibilityChildren() ?? []).contains(where: containsAccount)
    }
    expect(containsAccount(window), "Account missing from accessibility")
    edge.isCollapsed = true
    window.layoutIfNeeded()
    expect(
      account.isHiddenOrHasHiddenAncestor && profile.isHiddenOrHasHiddenAncestor, "hidden controls")
    expect(!containsAccount(window), "hidden Account in accessibility")
    // The offscreen window never receives AppKit’s key-window notification.
    host.isWindowKey = true
    let key = NSEvent.keyEvent(
      with: .keyDown, location: .zero, modifierFlags: .command,
      timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
      context: nil, characters: "j", charactersIgnoringModifiers: "j", isARepeat: false,
      keyCode: 38)!
    precondition(window.performKeyEquivalent(with: key), "unhandled Command-J")
    expect(test.id("opened").flatMap { host.snapshot?.text($0) } == "Opened 1", "Command-J")
    edge.isCollapsed = false
    window.layoutIfNeeded()
    expect(containsAccount(window) && frame(account).minY > pinned.minY, "resized toolbar")
    precondition(account.accessibilityPerformPress(), "Account press")
    expect(test.id("opened").flatMap { host.snapshot?.text($0) } == "Opened 2", "Account action")
    window.close()
    exit(0)
  }
}
