extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    let previous = NSWorkspace.shared.frontmostApplication
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let host = sessionView, let window,
      let registry = windowRegistryStorage as? MacWindowRegistry
    else { fatalError("missing window") }
    func until(_ label: String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(5)
      while !ready() {
        guard Date() < deadline else { fatalError(label) }
        RunLoop.main.run(until: Date().addingTimeInterval(0.01))
      }
    }
    func press(_ name: String) {
      guard let id = host.testIds.first(where: { $0.value == name })?.key,
        host.performAccessiblePress(id)
      else { fatalError(name) }
    }
    func panels() -> [NSPanel] {
      NSApp.windows.compactMap { $0 as? NSPanel }.filter { $0.isVisible && $0.title == "meter" }
    }
    until("hidden accessory") { host.firstFrameTime != nil && keptWindow.active }
    registry.appHandle = appHandle
    let ordinary = registry.openAuxiliaryWindow(
      planData: planData, url: "/hud/ordinary", title: "meter",
      size: NSSize(width: 320, height: 160),
      targetId: "exact:window:meter", reuse: true, epoch: exact_app_auth_epoch(appHandle),
      present: false)
    func checkFocus() {
      precondition(previous == NSWorkspace.shared.frontmostApplication)
      precondition(!window.isVisible && keptWindow.active && !host.retired)
      precondition(!ordinary.isVisible && ordinary.sessionView?.retired == false)
      precondition(registry.liveCount == 2)
    }
    func key(_ type: NSEvent.EventType, repeatKey: Bool = false) {
      let event = NSEvent.keyEvent(
        with: type, location: .zero, modifierFlags: [.option],
        timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
        context: nil, characters: "m", charactersIgnoringModifiers: "m", isARepeat: repeatKey,
        keyCode: 46)!
      if type == .keyDown {
        precondition(host.dispatchMacKeyEvent(event))
      } else {
        _ = host.monitorInput(event)
      }
    }
    key(.keyDown)
    until("show") { panels().count == 1 }
    let panel = panels()[0]
    let child = panel.contentView!.subviews.first as! SessionView
    precondition(panel.styleMask == [.nonactivatingPanel] && !panel.isOpaque)
    precondition(panel.backgroundColor.alphaComponent == 0 && panel.alphaValue == 1)
    precondition(panel.level == .statusBar && !panel.hidesOnDeactivate)
    precondition(
      panel.collectionBehavior.isSuperset(of: [.canJoinAllSpaces, .fullScreenAuxiliary]))
    checkFocus()
    key(.keyDown, repeatKey: true)
    press("change")
    until("update") { stringBytes { exact_session_url(child.session, $0) } == "/hud/two" }
    precondition(panels() == [panel])
    child.layoutSubtreeIfNeeded()
    let bitmap = child.bitmapImageRepForCachingDisplay(in: child.bounds)!
    child.cacheDisplay(in: child.bounds, to: bitmap)
    precondition(bitmap.colorAt(x: 0, y: 0)!.alphaComponent == 0)
    precondition(
      bitmap.colorAt(x: bitmap.pixelsWide / 2, y: bitmap.pixelsHigh / 2)!.alphaComponent == 1)
    key(.keyUp)
    key(.keyUp)
    until("dismiss") { panels().isEmpty && child.retired }
    checkFocus()
    press("notice")
    until("notice") { panels().count == 1 }
    let notice = panels()[0]
    precondition(notice.styleMask.contains(.utilityWindow) && notice.level == .floating)
    until("timer") { !notice.isVisible }
    checkFocus()
  }
}
