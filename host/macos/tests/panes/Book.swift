extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fatalError("missing window") }
    let main = PaneChecks(window: window, host: host)
    let menu = PaneMenu(window)
    menu.front(main)
    window.setContentSize(NSSize(width: 960, height: 600))
    expect(main.id("open") != nil, "missing link")
    main.press("open")
    expect(main.id("chapter") != nil, "missing book")
    let chapter = main.id("chapter")
    func save() -> NSButton? { main.items.first { $0.label == "Save" }?.view as? NSButton }
    func title(_ view: NSView) -> NSTextField? {
      if let text = view as? NSTextField, text.stringValue == "Book" { return text }
      for child in view.subviews {
        if let text = title(child) { return text }
      }
      return nil
    }
    func check(_ x: CGFloat, saved: Bool) {
      main.checkEdge(x)
      func placed() -> Bool {
        guard let action = save(), let back = main.items.dropFirst(2).first,
          back.itemIdentifier == MacToolbarHost.backId,
          let view = title(window.contentView!.superview!)
        else { return false }
        return window.title == "Book" && action.isEnabled != saved && main.id("chapter") == chapter
          && view.convert(view.bounds, to: nil).minX >= x
          && action.convert(action.bounds, to: nil).minX >= x
      }
      expect(placed(), main.report)
    }
    check(240, saved: false)
    main.drag(to: 320)
    check(320, saved: false)
    save()!.performClick(nil)
    main.toggleSidebar()
    check(0, saved: true)
    expect(menu.command() == "Show Sidebar", menu.command())
    main.shortcut()
    check(320, saved: true)
    window.setContentSize(NSSize(width: 500, height: 600))
    expect(
      main.toggle == nil && main.id("chapter") == chapter && save()?.isEnabled == false, main.report
    )
    expect(host.performNavigationBack(), "Back was refused")
    expect(window.title == macAppName && main.items.isEmpty, main.report)
    exit(0)
  }
}
