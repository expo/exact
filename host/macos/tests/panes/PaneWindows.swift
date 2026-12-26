extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView,
      let windows = windowRegistryStorage as? MacWindowRegistry
    else { fatalError("missing window") }
    let main = PaneChecks(window: window, host: host)
    let view = PaneMenu(window)

    view.front(main)
    expect(main.id("open") != nil, "no library")
    main.press("open")
    main.shows(library: true, "the first window opens")
    expect(view.command() == "Hide Sidebar", view.command())

    main.press("second")
    let find = { windows.findWindow(sessionId: 0, targetId: "exact:window:notes") }
    expect(find()?.sessionView?.testIds.isEmpty == false, "no second window")
    let second = PaneChecks(window: find()!, host: find()!.sessionView!)
    view.front(second)
    second.press("open")
    second.shows(library: true, "the second window opens")

    // The menu and its shortcut answer for the key window only.
    view.choose()
    second.shows(library: false, "the menu in the second window")
    main.shows(library: true, "the first window beside it")
    expect(view.command() == "Show Sidebar", view.command())
    view.front(main)
    expect(view.command() == "Hide Sidebar", view.command())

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
    expect(view.command() == "Hide Sidebar", view.command())
    main.press("hide")
    main.shows(library: false, "the app hides the library")
    view.choose()
    main.shows(library: true, "the menu shows it again")

    // A command of the app with the same shortcut takes it from the menu.
    let heard = { main.id("heard").flatMap { host.snapshot?.text($0) } ?? "" }
    main.press("own")
    expect(!view.menu.items.contains { $0.keyEquivalent == "s" }, "the menu kept the shortcut")
    main.shortcut()
    expect(heard() == "saved", "the app heard \(heard())")
    main.shows(library: true, "the shortcut of the app")
    exit(0)
  }
}
