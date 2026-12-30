extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView,
      let sidebar = window.contentViewController as? MacTabSidebar
    else { fatalError("missing window or sidebar") }
    let test = SidebarChecks(window: window, host: host, sidebar: sidebar)
    let key: @convention(block) (AnyObject) -> Bool = { _ in true }
    class_replaceMethod(
      ExactWindow.self, #selector(getter: NSWindow.isKeyWindow), imp_implementationWithBlock(key),
      "B@:")
    window.appearance = NSAppearance(named: .darkAqua)
    window.orderFrontRegardless()
    let full = window.contentLayoutRect.width
    window.layoutIfNeeded()

    expect(
      macCustomSidebarPane(host) != nil && test.edge >= 160
        && abs(host.bounds.width - (full - test.edge)) <= 2,
      "custom sidebar did not mount: edge=\(test.edge), host=\(host.bounds), full=\(full)")
    expect(test.items.isEmpty, "unexpected forced toolbar items \(test.items)")
    guard let pane = macCustomSidebarPane(host) else { fatalError("missing custom pane") }
    guard let navHome = test.view("nav-Home") else { fatalError("missing nav-Home") }
    expect(navHome.isDescendant(of: pane), "nav-Home is not inside native sidebar pane")
    guard let search = test.view("sidebar-search") as? NSTextField else {
      fatalError("missing search field")
    }
    expect(
      search.isDescendant(of: pane) && pane.safeAreaInsets.top > 0
        && search.convert(search.bounds, to: pane).minY >= pane.safeAreaInsets.top
        && navHome.convert(navHome.bounds, to: pane).minY >= pane.safeAreaInsets.top
        && !sidebar.splitViewItems[0].canCollapse,
      "sidebar controls overlap the title bar or the pane can collapse")
    expect(test.view("figures-canvas") != nil, "missing figures canvas")

    if let root = window.contentView {
      root.layoutSubtreeIfNeeded()
      if let rep = root.bitmapImageRepForCachingDisplay(in: root.bounds) {
        root.cacheDisplay(in: root.bounds, to: rep)
        if let png = rep.representation(using: .png, properties: [:]) {
          try! png.write(to: URL(fileURLWithPath: "custom-sidebar.png"), options: .atomic)
        }
      }
    }

    let library = test.view("nav-Library")!
    let middle = NSPoint(x: library.bounds.midX, y: library.bounds.midY)
    let click = NSEvent.mouseEvent(
      with: .rightMouseDown, location: library.convert(middle, to: nil), modifierFlags: [],
      timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
      context: nil, eventNumber: 1, clickCount: 1, pressure: 1)!
    host.contentHit(at: click.locationInWindow)?.rightMouseDown(with: click)
    let menus = host.menuHostStorage as! MacMenuHost
    expect(
      menus.activeContextMenu?.items.map(\.title) == ["Pick"],
      "a right click in the pane opens no menu")
    menus.activeContextMenu!.performActionForItem(at: 0)
    expect(search.stringValue == "picked", "the menu of the pane did not act")

    expect(host.postScriptText(test.id("sidebar-search")!, "hello"), "sidebar input failed")
    expect(search.stringValue == "hello", "the search field did not show the edit")
    expect(
      macCustomSidebarPane(host) === pane && !sidebar.splitViewItems[0].isCollapsed
        && abs(host.bounds.width - (full - test.edge)) <= 2,
      "sidebar collapsed unexpectedly")
    let edge = test.edge
    let width = search.bounds.width
    sidebar.splitView.setPosition(edge < 210 ? 240 : 180, ofDividerAt: 0)
    window.layoutIfNeeded()
    expect(
      macCustomSidebarPane(host) === pane && abs(test.edge - edge) > 20
        && abs((search.bounds.width - width) - (test.edge - edge)) <= 2,
      "divider moved from \(edge) to \(test.edge), search from \(width) to \(search.bounds.width)")

    expect(
      test.width("window-width") == full,
      "exactViewport width changed from \(full) to \(test.width("window-width"))")
    test.press("advance")
    expect(
      macCustomSidebarPane(host) == nil && sidebar.splitViewItems[0].isCollapsed
        && abs(host.bounds.width - full) <= 2,
      "closing the sidebar left the page at \(host.bounds.width) of \(full)")
    test.press("advance")
    expect(
      macCustomSidebarPane(host).map { search.isDescendant(of: $0) && navHome.isDescendant(of: $0) }
        == true && !search.isHiddenOrHasHiddenAncestor && search.stringValue == "hello"
        && test.edge >= 160 && abs(host.bounds.width - (full - test.edge)) <= 2,
      "the controls did not return when the sidebar reopened")
    test.press("advance")
    expect(
      macCustomSidebarPane(host).map { test.view("other")?.isDescendant(of: $0) == true } == true,
      "the earlier aside did not take the pane")
    // The retiring owner reports its release on the next turn. Check this revision first.
    let inline = search.isDescendant(of: host) && navHome.isDescendant(of: host)
    expect(inline, "the previous sidebar controls did not return inline on handoff")
    expect(
      !search.isHiddenOrHasHiddenAncestor && !search.visibleRect.isEmpty,
      "the inline search field is hidden")
    window.close()
    exit(0)
  }
}
