extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView,
      let windows = windowRegistryStorage as? MacWindowRegistry
    else { fatalError("missing window") }
    if CommandLine.arguments.contains("--exact-exit-after-probe") {
      if CommandLine.arguments.contains("--save-width") {
        MacSplitSetting(key: host.splitKey(1)! + ".width").value = 368
      }
      // Let the queued first frame publish the report or refuse it.
      expect(false, "probe did not exit")
    }
    let main = PaneChecks(window: window, host: host)
    let view = PaneMenu(window)

    view.front(main)
    let relaunch = CommandLine.arguments.contains("--relaunch")
    func drag(_ pane: PaneChecks, to width: CGFloat) {
      var stops = [NSView]()
      pane.host.routeDividers.appendStops(to: &stops, in: pane.window)
      let divider = stops[0]
      func mouse(_ type: NSEvent.EventType, _ x: CGFloat) -> NSEvent {
        NSEvent.mouseEvent(
          with: type, location: pane.host.convert(NSPoint(x: x, y: 200), to: nil),
          modifierFlags: [], timestamp: 0, windowNumber: pane.window.windowNumber, context: nil,
          eventNumber: 1, clickCount: 1, pressure: 1)!
      }
      divider.mouseDown(with: mouse(.leftMouseDown, 320))
      divider.mouseDragged(with: mouse(.leftMouseDragged, width))
      divider.mouseUp(with: mouse(.leftMouseUp, width))
      expect(pane.span("library") == [0, width], "drag")
    }

    if CommandLine.arguments.contains("--exact-settings-dir") {
      if relaunch {
        expect(view.command() == "Show Sidebar" && main.span("library") == nil, "probe hidden")
        view.choose()
        expect(main.span("library") == [0, 368], "probe width")
      } else {
        expect(
          main.span("library") == [0, 320],
          "fresh probe got \(String(describing: main.span("library")))")
        main.press("open")
        main.shows(library: true, "fresh probe")
        drag(main, to: 368)
        view.choose()
        main.shows(library: false, "hide in probe")
      }
      exit(0)
    }
    if relaunch {
      expect(view.command() == "Show Sidebar" && main.span("library") == nil, "main hidden")
      view.choose()
      expect(main.span("library") == [0, 288], "main width")
    }
    expect(main.id("open") != nil, "no library")
    main.press("open")
    if !relaunch { main.shows(library: true, "the first window opens") }
    expect(view.command() == "Hide Sidebar", view.command())

    main.press("second")
    let find = { windows.findWindow(sessionId: 0, targetId: "exact:window:notes") }
    expect(find()?.sessionView?.testIds.isEmpty == false, "no second window")
    let second = PaneChecks(window: find()!, host: find()!.sessionView!)
    view.front(second)
    expect(host.commandWindow?.sessionView === second.host, "commands still reach the first window")
    if relaunch {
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
      expect(main.span("library") == [0, 288], "the primary window kept its own width")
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
    let key = host.splitKey(1)!
    expect(UserDefaults.standard.bool(forKey: key + ".hidden"), "app replaced the menu choice")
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
    drag(second, to: 352)
    view.choose()
    second.shows(library: false, "hide before quitting")
    view.front(main)
    main.press("own")
    expect(view.command() == "Hide Sidebar", view.command())
    drag(main, to: 288)
    view.choose()
    main.shows(library: false, "hide the main library before quitting")
    exit(0)
  }
}
