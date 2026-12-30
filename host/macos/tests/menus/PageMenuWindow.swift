@MainActor private final class PageTracking { var menus: [NSMenu] = [] }

extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    let host = sessionView!
    let window = self.window!
    func until(_ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(10)
      while !ready() {
        precondition(Date() < deadline)
        RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
    }
    until { host.firstFrameTime != nil }
    window.becomeKey()
    let dialogs = host.dialogHostStorage as! MacDialogHost
    let id = host.testIds.first { $0.value == "sort-button" }!.key
    let button = host.views[id] as! SceneControlView
    let tracking = PageTracking()
    var menus: [NSMenu] { tracking.menus }
    let token = NotificationCenter.default.addObserver(
      forName: NSMenu.didBeginTrackingNotification, object: nil, queue: nil
    ) { note in
      MainActor.assumeIsolated {
        let menu = note.object as! NSMenu
        tracking.menus.append(menu)
        CFRunLoopPerformBlock(CFRunLoopGetMain(), RunLoop.Mode.eventTracking.rawValue as CFString) {
          if tracking.menus.count == 1 { menu.performActionForItem(at: 1) }
          menu.cancelTracking()
        }
      }
    }
    defer { NotificationCenter.default.removeObserver(token) }
    if ProcessInfo.processInfo.arguments.contains("--exact-background") {
      precondition(host.performAccessiblePress(id) && menus.isEmpty && dialogs.surfaceCount == 1)
      return
    }
    window.sendEvent(
      NSEvent.mouseEvent(
        with: .leftMouseDown, location: button.convert(NSPoint(x: 5, y: 5), to: nil),
        modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
        windowNumber: window.windowNumber, context: nil,
        eventNumber: 1, clickCount: 1, pressure: 1)!)
    guard let menu = menus.first else {
      fatalError("Expected menu, got \(dialogs.nativePopovers.popovers.count) native popovers")
    }
    precondition(menu.items.map(\.title) == ["Name", "Date", "Size"])
    precondition(menu.items.map(\.state) == [.on, .off, .off])
    until {
      guard let scene = host.snapshot else { return false }
      return scene.children(id).contains { scene.text($0) == "Sort by Date" }
    }
    precondition(window.makeFirstResponder(button))
    func key(_ code: UInt16, _ text: String) {
      let event = NSEvent.keyEvent(
        with: .keyDown, location: .zero, modifierFlags: [],
        timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
        context: nil, characters: text, charactersIgnoringModifiers: text, isARepeat: false,
        keyCode: code)!
      window.sendEvent(event)
      precondition(window.firstResponder === button)
    }
    key(49, " ")
    key(125, "\u{F701}")
    precondition(menus.count == 3)
    for reopened in menus.dropFirst() {
      precondition(reopened.items.map(\.state) == [.off, .on, .off])
    }
    func press(_ name: String) {
      let target = host.testIds.first { $0.value == name }!.key
      precondition(host.performAccessiblePress(target))
    }
    press("options")
    let items = menus.last!.items
    if #available(macOS 14, *) { precondition(items.first?.title == "Actions") }
    precondition(items.first { $0.title == "Reset" }?.isEnabled == false)
    precondition(items.last?.submenu?.items.map(\.title) == ["Size"])
    press("details")
    precondition(menus.count == 4 && dialogs.nativePopovers.popovers.count == 1)
  }
}
