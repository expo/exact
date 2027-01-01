extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let host = sessionView, let window else { fatalError("no window") }
    func find(_ name: String) -> UInt32 { host.testIds.first { $0.value == name }!.key }
    func text(_ name: String) -> String? { host.snapshot?.text(find(name)) }
    func until(_ label: String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(10)
      while !ready() {
        guard Date() < deadline else { fatalError("waiting for \(label)") }
        _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
    }
    until("mount") { host.firstFrameTime != nil }
    window.becomeKey()
    var loaded: MenuModule?
    AppModuleHost.attached(to: host)?.forEachModule { loaded = $0 as? MenuModule }
    guard let presenter = loaded, let menus = host.menuHostStorage as? MacMenuHost,
      let select = host.views[find("select")] as? SceneSelectView
    else { fatalError("missing module or controls") }
    let before = host.views[find("before")]!
    let after = host.views[find("after")]!
    let container = host.views[find("module")] as! SceneNativeViewContainer
    let marker = container.instance as! MenuMarker
    func tab(from origin: NSView, to target: NSView, backward: Bool = false) {
      guard window.makeFirstResponder(origin) else { fatalError("Tab origin refused focus") }
      if backward {
        window.selectKeyView(preceding: origin)
      } else {
        window.selectKeyView(following: origin)
      }
      guard window.firstResponder === target else {
        fatalError("Tab from \(type(of: origin)) missed \(type(of: target))")
      }
    }
    tab(from: before, to: after)
    let revision = host.snapshot!.header.revision
    let first = marker.replacePage()
    tab(from: before, to: first)
    let count = host.keyLoopRebuildCount
    tab(from: first, to: after)
    tab(from: after, to: first, backward: true)
    precondition(host.keyLoopRebuildCount == count)
    precondition(window.makeFirstResponder(after))
    let second = marker.replacePage()
    precondition(first.window == nil)
    tab(from: after, to: second, backward: true)
    tab(from: before, to: second)
    precondition(host.snapshot!.header.revision == revision)
    container.blocked = true
    tab(from: before, to: after)
    container.blocked = false
    tab(from: before, to: second)
    marker.page = before
    tab(from: before, to: after)
    // The offsets count the visible text, whatever VoiceOver says for it.
    let headline = host.views[find("headline")]!
    guard let label = headline as? any ExactTextMark,
      let words = headline.accessibilityValue() as? String
    else { fatalError("the shaped label takes no mark") }
    func drawn() -> Data {
      let bitmap = headline.bitmapImageRepForCachingDisplay(in: headline.bounds)!
      headline.cacheDisplay(in: headline.bounds, to: bitmap)
      return bitmap.tiffRepresentation!
    }
    let plain = drawn()
    label.markText((words as NSString).range(of: "headline"))
    precondition(drawn() != plain, "the mark is missing")
    label.markText((words as NSString).range(of: "missing"))
    precondition(drawn() == plain, "the mark stayed")
    let button = select.popup
    let items = button.itemArray
    button.performClick(nil)
    let stale = presenter.finish!
    precondition(button.accessibilityPerformPress())
    stale(items[1])
    presenter.finish!(items[2])
    precondition(button.indexOfSelectedItem == 0)
    let space = NSEvent.keyEvent(
      with: .keyDown, location: .zero, modifierFlags: [],
      timestamp: ProcessInfo.processInfo.systemUptime,
      windowNumber: window.windowNumber, context: nil, characters: " ",
      charactersIgnoringModifiers: " ",
      isARepeat: false, keyCode: 49)!
    button.keyDown(with: space)
    presenter.finish!(NSMenuItem(title: "Folder", action: nil, keyEquivalent: ""))
    precondition(button.indexOfSelectedItem == 0)
    button.performClick(nil)
    let choose = presenter.finish!
    choose(items[1])
    choose(items[0])
    until("distinct value") { text("choice") == "second" && text("count") == "1" }
    precondition(button.indexOfSelectedItem == 1 && presenter.presentations == 4)
    func offer() -> Bool {
      precondition(host.triggerContextMenu(for: find("message"), at: .zero))
      until("context menu") { menus.activeContextMenu != nil }
      return menus.offerContextMenu(menus.activeContextMenu!, in: host, at: .zero)
    }
    presenter.accept = false
    precondition(!offer())
    precondition(menus.activeContextMenu != nil && text("count") == "1")
    presenter.accept = true
    precondition(offer())
    until("single context action") { text("count") == "2" }
    precondition(presenter.presentations == 6 && menus.activeContextMenu == nil)
    // A page button offers its menu too. The offscreen dialog host would keep it a popover.
    let dialogs = MacDialogHost(background: false)
    dialogs.host = host
    host.dialogHostStorage = dialogs
    precondition(host.performAccessiblePress(find("pull")))
    until("pull-down action") { text("count") == "3" }
    // This presenter answers at once, so one event covers the opening and the close.
    until("pull-down toggle") { text("pulled") == "closed " }
    precondition(presenter.presentations == 7 && menus.activeContextMenu == nil)
    precondition(dialogs.surfaceCount == 0 && !menus.hasMenuRequest)

    // A second press closes a delayed presentation. Its late reply cannot close the next one.
    presenter.delay = true
    func pull() { precondition(host.performAccessiblePress(find("pull"))) }
    pull()
    until("delayed opening") { text("pulled") == "closed open " }
    let late = presenter.finish!
    let firstMenu = menus.activeContextMenu!
    var dismissed = false
    let observer = NotificationCenter.default.addObserver(
      forName: NSMenu.didEndTrackingNotification, object: firstMenu, queue: nil
    ) { _ in MainActor.assumeIsolated { dismissed = true } }
    defer { NotificationCenter.default.removeObserver(observer) }
    pull()
    precondition(dismissed && presenter.presentations == 8 && menus.activeContextMenu == nil)
    until("second press") { text("pulled") == "closed open closed " }
    pull()
    until("reopening") { text("pulled") == "closed open closed open " }
    let active = menus.activeContextMenu!
    late(nil)
    var delivered = false
    DispatchQueue.main.async { delivered = true }
    until("late dismissal") { delivered }
    precondition(menus.activeContextMenu === active && text("pulled") == "closed open closed open ")
    presenter.finish!(active.items[0])
    until("last choice") {
      text("count") == "4" && text("pulled") == "closed open closed open closed "
    }
    precondition(menus.activeContextMenu == nil && !menus.hasMenuRequest)
  }
}
