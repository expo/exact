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
    expect(!window.isVisible && list.numberOfRows == 43, "offscreen decks \(list.numberOfRows)")
    expect(
      test.view("inline")?.isDescendant(of: host) == true, "tab sidebar displaced the inline aside")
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
    expect(profile.superview is AppRoutePane, "first header lost its pane")
    let headerPane = profile.superview as! AppRoutePane
    let footerPane = footer.superview as! AppRoutePane
    expect(test.view("duplicate")?.window == nil, "duplicate on page")
    expect(headerPane.subviews == [profile], "stacked headers \(headerPane.subviews)")
    // The offscreen window never receives AppKit’s key-window notification.
    host.isWindowKey = true
    let link = test.view("link")!
    func mouse(_ type: NSEvent.EventType, _ box: NSRect) -> NSEvent {
      NSEvent.mouseEvent(
        with: type, location: NSPoint(x: box.midX, y: box.midY), modifierFlags: [],
        timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
        context: nil, eventNumber: 1, clickCount: 1, pressure: 1)!
    }
    func text(_ name: String) -> String? { test.id(name).flatMap { host.snapshot?.text($0) } }
    for pane in [headerPane, footerPane, test.view("pinned")!.superview!] {
      expect(
        pane.trackingAreas.contains { $0.owner === host && $0.options.contains(.mouseMoved) },
        "missing pointer tracking on \(pane)")
    }
    host.mouseMoved(with: mouse(.mouseMoved, frame(link)))
    expect(text("hover") == "Over", "profile hover \(frame(link))")
    let click = mouse(.rightMouseDown, frame(account))
    host.contentHit(at: click.locationInWindow)?.rightMouseDown(with: click)
    let menus = host.menuHostStorage as! MacMenuHost
    expect(menus.activeContextMenu?.items.map(\.title) == ["Refresh profile"], "Account menu")
    menus.activeContextMenu!.performActionForItem(at: 0)
    // An unordered window drops mouse clicks. Dispatch to the responder at each hit.
    func clickLink(_ view: NSView) {
      let box = frame(view)
      let down = mouse(.leftMouseDown, box)
      let hit = host.contentHit(at: down.locationInWindow)
      expect(hit === view, "link hit \(String(describing: hit)) at \(box)")
      hit?.mouseDown(with: down)
      hit?.mouseUp(with: mouse(.leftMouseUp, box))
    }
    expect(host.currentCursor === NSCursor.pointingHand, "profile cursor")
    clickLink(link)
    expect(text("url") == "/deck/42", "profile link")
    window.layoutIfNeeded()
    let group = list.item(atRow: 2)!
    let expanded = footerPane.frame.minY
    list.collapseItem(group)
    window.layoutIfNeeded()
    expect(footerPane.frame.minY < expanded, "footer stayed below the collapsed decks")
    list.expandItem(group)
    window.layoutIfNeeded()
    expect(footerPane.frame.minY == expanded, "footer did not follow the expanded decks")
    let pinned = frame(account)
    footer.scrollToVisible(footer.bounds)
    let last = list.convert(list.rect(ofRow: list.numberOfRows - 1), to: nil)
    expect(
      !frame(clip).intersects(frame(profile)) && frame(account) == pinned && !pinned.isEmpty, "pin")
    expect(
      last.minY >= frame(footer).maxY && frame(footer).minY >= pinned.maxY
        && frame(clip).contains(frame(footer)) && frame(clip).contains(last),
      "last \(last) footer \(frame(footer)) account \(pinned)")
    let point = NSPoint(x: last.midX, y: last.midY)
    let root = window.contentView!
    let hit = root.hitTest(root.superview!.convert(point, from: nil))
    expect(hit?.isDescendant(of: list) == true && list.target === sidebar, "outline responder")
    let row = list.row(at: list.convert(point, from: nil))
    expect(row == list.numberOfRows - 1, "last row hit \(row)")
    _ = sidebar.outlineView(list, selectionIndexesForProposedSelection: [row])
    expect(text("url") == "/deck/39", "last deck \(text("url") ?? "-")")
    window.layoutIfNeeded()
    footer.scrollToVisible(footer.bounds)
    clickLink(test.view("refresh")!)
    expect(text("url") == "/deck/41", "footer link")
    expect(!window.isVisible, "pointer test showed the window")
    func containsAccount(_ element: Any) -> Bool {
      guard let item = element as? NSAccessibilityProtocol else { return false }
      return item.accessibilityLabel() == "Account"
        || (item.accessibilityChildren() ?? []).contains(where: containsAccount)
    }
    expect(containsAccount(window), "Account missing from accessibility")
    expect(test.stops().contains(account), "Account missing from Tab order")
    precondition(window.makeFirstResponder(account) && window.firstResponder === account)
    edge.isCollapsed = true
    window.layoutIfNeeded()
    expect(
      account.isHiddenOrHasHiddenAncestor && profile.isHiddenOrHasHiddenAncestor, "hidden controls")
    expect(!containsAccount(window), "hidden Account in accessibility")
    expect(window.firstResponder !== account, "collapsed Account still focused")
    expect(!test.stops().contains { $0.isDescendant(of: edge.viewController.view) }, "hidden stop")
    let key = NSEvent.keyEvent(
      with: .keyDown, location: .zero, modifierFlags: .command,
      timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
      context: nil, characters: "j", charactersIgnoringModifiers: "j", isARepeat: false,
      keyCode: 38)!
    precondition(window.performKeyEquivalent(with: key), "unhandled Command-J")
    expect(text("opened") == "Opened 1", "Command-J")
    edge.isCollapsed = false
    window.layoutIfNeeded()
    expect(test.stops().contains(account), "Account missing after reopening")
    expect(containsAccount(window) && frame(account).minY > pinned.minY, "resized toolbar")
    precondition(account.accessibilityPerformPress(), "Account press")
    expect(text("opened") == "Opened 2", "Account action")
    expect(headerPane.subviews == [test.view("duplicate")!], "replacement header")
    expect(footerPane.superview == nil && footerPane.onLayout == nil, "removed footer")
    let replacement = test.view("duplicate")!
    mountSidebarContent(edge, host, host.snapshot!, nil)
    expect(replacement.isDescendant(of: host) && headerPane.onLayout == nil, "detached header")
    window.close()
    exit(0)
  }
}
