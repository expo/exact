extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fatalError("missing window") }
    let main = PaneChecks(window: window, host: host)
    let menu = PaneMenu(window)
    menu.front(main)
    window.setContentSize(NSSize(width: 960, height: 600))
    expect(main.id("open") != nil, "missing link")
    let bar = main.bar
    func mark() -> NSImageView? { main.items.compactMap { $0.view as? NSImageView }.first }
    func check(_ x: CGFloat) {
      main.checkEdge(x)
      func centered() -> Bool {
        window.layoutIfNeeded()
        guard let view = mark(), view.window === window, let page = main.detail,
          let settings = main.items.dropFirst(2).first?.view
        else { return false }
        let mid = page.convert(page.bounds, to: nil).midX
        return abs(view.convert(view.bounds, to: nil).midX - mid) <= 1
          && settings.convert(settings.bounds, to: nil).minX >= x
          && main.bar === bar && window.title == "All Decks"
          && main.items.dropFirst(2).map(\.label) == ["Settings", "All Decks", "Add"]
      }
      expect(centered(), main.report)
    }
    check(240)
    main.drag(to: 360)
    check(360)
    main.toggleSidebar()
    check(0)
    main.toggleSidebar()
    check(360)
    window.setContentSize(NSSize(width: 600, height: 600))
    expect(
      main.bar?.visibleItems?.map(\.label).suffix(2) == ["Settings", "Add"]
        && mark()?.window == nil && main.toggle?.isEnabled == true, main.report)
    (main.items.last?.view as? NSButton)?.performClick(nil)
    expect(main.id("cards").flatMap { host.snapshot?.text($0) } == "Cards 1", main.report)
    (main.items.dropFirst(2).first?.view as? NSButton)?.performClick(nil)
    expect(main.id("cards").flatMap { host.snapshot?.text($0) } == "Cards 0", main.report)
    window.setContentSize(NSSize(width: 960, height: 600))
    check(360)
    main.press("open")
    expect(mark() == nil && window.title == "Deck" && main.bar === bar, main.report)
    let back = main.items.last!
    expect(back.itemIdentifier == MacToolbarHost.backId, main.report)
    let pressed = NSApp.sendAction(back.action!, to: back.target, from: back)
    expect(pressed, "Back was refused")
    check(360)
    window.setContentSize(NSSize(width: 500, height: 600))
    expect(main.items.map(\.label) == ["Browse"] && window.title == "Library", main.report)
    window.setContentSize(NSSize(width: 960, height: 600))
    check(360)
    exit(0)
  }
}
