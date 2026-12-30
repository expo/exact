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
    expect(host.commandWindow?.sessionView === second.host, "commands still reach the first window")
    if CommandLine.arguments.contains("--relaunch") {
      expect(
        view.command() == "Show Sidebar" && second.span("library") == nil,
        "reopened with \(view.command()), library \(String(describing: second.span("library")))")
      view.choose()
      expect(second.span("library") == [0, 352], "lost the saved width")
      second.press("open")
      let size = second.host.bounds.size
      second.window.setContentSize(CGSize(width: 500, height: size.height))
      expect(second.host.bounds.width < 600 && second.span("library") == nil, "compact")
      second.window.setContentSize(size)
      expect(second.span("library") == [0, 352], "lost the width after compact layout")
      main.shows(library: true, "the primary window kept its own width")
      exit(0)
    }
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

    // A press waits while the worker has no room.
    macSplitQueueFull = true
    view.choose()
    expect(view.command() == "Show Sidebar", view.command())
    macSplitQueueFull = false
    host.take()
    main.shows(library: false, "the press that waited")

    // A command of the app without a menu item takes the shortcut, in its own window alone.
    let heard = { main.id("heard").flatMap { host.snapshot?.text($0) } ?? "" }
    main.press("hush")
    expect(view.command() == "none", "the menu shows the shortcut of the app")
    main.shortcut()
    expect(heard() == "kept", "the app heard \(heard())")
    view.front(second)
    expect(view.command() == "Show Sidebar", view.command())
    view.front(main)
    expect(view.command() == "none", "the menu took the shortcut back")

    // A second press takes back the one that waits. The worker answers in order.
    macSplitQueueFull = true
    view.toggle()
    view.toggle()
    macSplitQueueFull = false
    host.take()
    main.press("hush")
    expect(view.command() == "Show Sidebar", view.command())
    main.shows(library: false, "two presses that waited")
    view.choose()
    main.shows(library: true, "the menu shows the library")

    // So does a command with a menu item.
    main.press("own")
    expect(!view.menu.items.contains { $0.keyEquivalent == "s" }, "the menu kept the shortcut")
    main.shortcut()
    expect(heard() == "saved", "the app heard \(heard())")
    main.shows(library: true, "the shortcut of the app")
    view.front(second)
    view.choose()
    second.shows(library: true, "show before resizing")
    var stops = [NSView]()
    second.host.routeDividers.appendStops(to: &stops, in: second.window)
    let divider = stops[0]
    func mouse(_ type: NSEvent.EventType, _ x: CGFloat) -> NSEvent {
      NSEvent.mouseEvent(
        with: type, location: second.host.convert(NSPoint(x: x, y: 200), to: nil),
        modifierFlags: [], timestamp: 0, windowNumber: second.window.windowNumber, context: nil,
        eventNumber: 1, clickCount: 1, pressure: 1)!
    }
    divider.mouseDown(with: mouse(.leftMouseDown, 320))
    divider.mouseDragged(with: mouse(.leftMouseDragged, 352))
    divider.mouseUp(with: mouse(.leftMouseUp, 352))
    expect(second.span("library") == [0, 352], "drag")
    view.choose()
    second.shows(library: false, "hide before quitting")
    exit(0)
  }
}
