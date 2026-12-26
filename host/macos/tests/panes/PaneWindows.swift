/// Waits for the engine, which answers from its worker. A release build stops without a word, so
/// the report names the check.
@MainActor private func expect(
  _ holds: @autoclosure () -> Bool, _ what: @autoclosure () -> String, line: Int = #line
) {
  let end = Date().addingTimeInterval(5)
  while Date() < end {
    if holds() { return }
    _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.01))
  }
  try! "line \(line) \(what())".write(toFile: "report.json", atomically: true, encoding: .utf8)
  preconditionFailure()
}

@MainActor private struct PaneChecks {
  let window: NSWindow
  let host: SessionView

  func id(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
  func view(_ name: String) -> NSView? { id(name).flatMap { host.views[$0] } }
  func press(_ name: String) { _ = host.performAccessiblePress(id(name)!) }

  /// The left edge and the width of a page in the window, or nil while it is out of sight.
  func span(_ name: String) -> [CGFloat]? {
    guard let page = view(name), !page.isHiddenOrHasHiddenAncestor else { return nil }
    let box = page.convert(page.bounds, to: host)
    return [box.minX, box.width]
  }

  func shows(library: Bool, _ what: String, line: Int = #line) {
    let width = host.bounds.width
    let answers = { id("answers").flatMap { host.snapshot?.text($0) } ?? "" }
    let dividers = {
      var stops: [NSView] = []
      host.routeDividers.appendStops(to: &stops, in: window)
      return stops.count
    }
    expect(
      span("library") == (library ? [0, 320] : nil)
        && span("article") == (library ? [320, width - 320] : [0, width])
        && answers() == "\(!library) false" && dividers() == (library ? 1 : 0),
      "\(what): library \(String(describing: span("library"))), "
        + "article \(String(describing: span("article"))) of \(width), \(answers()), "
        + "\(dividers()) dividers",
      line: line)
  }

  func shortcut() {
    let event = NSEvent.keyEvent(
      with: .keyDown, location: .zero, modifierFlags: [.command, .control],
      timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
      context: nil, characters: "\u{13}", charactersIgnoringModifiers: "s", isARepeat: false,
      keyCode: 1)!
    NSApp.sendEvent(event)
  }
}

extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView,
      let windows = windowRegistryStorage as? MacWindowRegistry,
      let menu = NSApp.mainMenu?.items.first(where: { $0.identifier?.rawValue == "View" })?.submenu
    else { fatalError("missing window or View menu") }
    let main = PaneChecks(window: window, host: host)
    // AppKit gives the keys to a window of the active app alone, and this process can start in the
    // background. The menu bar looks for its target in the window that these getters name.
    var key: NSWindow = window
    let holds: @convention(block) (AnyObject) -> Bool = { $0 === key }
    for getter in [
      #selector(getter: NSWindow.isKeyWindow), #selector(getter: NSWindow.isMainWindow),
    ] {
      class_replaceMethod(ExactWindow.self, getter, imp_implementationWithBlock(holds), "B@:")
    }
    let named: @convention(block) (AnyObject) -> NSWindow? = { _ in key }
    for getter in [
      #selector(getter: NSApplication.keyWindow), #selector(getter: NSApplication.mainWindow),
    ] {
      class_replaceMethod(NSApplication.self, getter, imp_implementationWithBlock(named), "@@:")
    }
    func front(_ checks: PaneChecks) {
      let last = key
      key = checks.window
      last.resignKey()
      key.orderFrontRegardless()
      key.becomeKey()
    }
    /// The title of the menu item, as the open menu shows it.
    func command() -> String {
      menu.update()
      let item = menu.items.first { $0.keyEquivalent == "s" }
      return item.map { $0.isEnabled ? $0.title : "\($0.title), disabled" } ?? "none"
    }
    func choose() {
      menu.update()
      menu.performActionForItem(at: menu.items.firstIndex { $0.keyEquivalent == "s" }!)
    }

    front(main)
    expect(main.id("open") != nil, "no library")
    main.press("open")
    main.shows(library: true, "the first window opens")
    expect(command() == "Hide Sidebar", command())

    main.press("second")
    let find = { windows.findWindow(sessionId: 0, targetId: "exact:window:notes") }
    expect(find()?.sessionView?.testIds.isEmpty == false, "no second window")
    let second = PaneChecks(window: find()!, host: find()!.sessionView!)
    front(second)
    second.press("open")
    second.shows(library: true, "the second window opens")

    // The menu and its shortcut answer for the key window only.
    choose()
    second.shows(library: false, "the menu in the second window")
    main.shows(library: true, "the first window beside it")
    expect(command() == "Show Sidebar", command())
    front(main)
    expect(command() == "Hide Sidebar", command())

    // The search field has the focus when its pane hides.
    let search = macFocusTargetView(main.view("search")!)
    expect(window.makeFirstResponder(search), "the search field")
    main.shortcut()
    main.shows(library: false, "the shortcut in the first window")
    let note = macFocusTargetView(main.view("note")!)
    expect(
      (window.firstResponder as? NSView)?.isDescendant(of: note) == true,
      "the focus is at \(String(describing: window.firstResponder))")
    second.shows(library: false, "the second window beside it")

    // The app and the menu change the same choice.
    main.press("show")
    main.shows(library: true, "the app shows the library")
    expect(command() == "Hide Sidebar", command())
    main.press("hide")
    main.shows(library: false, "the app hides the library")
    choose()
    main.shows(library: true, "the menu shows it again")

    // A command of the app with the same shortcut takes it from the menu.
    let heard = { main.id("heard").flatMap { host.snapshot?.text($0) } ?? "" }
    main.press("own")
    expect(!menu.items.contains { $0.keyEquivalent == "s" }, "the menu kept the shortcut")
    main.shortcut()
    expect(heard() == "saved", "the app heard \(heard())")
    main.shows(library: true, "the shortcut of the app")
    exit(0)
  }
}
