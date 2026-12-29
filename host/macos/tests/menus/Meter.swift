import ExactAppModules

private final class PanelDrag: NSView {
  override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
  override func mouseDown(with event: NSEvent) {}

  override func mouseDragged(with event: NSEvent) {
    NotificationCenter.default.post(name: NSWindow.willMoveNotification, object: window)
  }
}

private func checkPanelPlacement() {
  let primary = PanelScreen(id: 1, work: NSRect(x: 10, y: 0, width: 800, height: 600))
  var second = PanelScreen(id: 2, work: NSRect(x: -900, y: -50, width: 900, height: 600))
  let size = NSSize(width: 300, height: 48)
  let targets: [(PanelEdge, CGFloat, CGFloat)] = [
    (.left, -888, 226), (.right, -312, 226), (.top, -600, 490), (.bottom, -600, -38),
    (.topLeft, -888, 490), (.topRight, -312, 490),
    (.bottomLeft, -888, -38), (.bottomRight, -312, -38),
  ]
  for (edge, x, y) in targets {
    let result = edge.place(on: [primary, second], display: 2, size: size, inset: 12)!
    precondition(result.display == 2 && result.origin == NSPoint(x: x, y: y))
  }
  second.work.size.width -= 70
  func right(_ screens: [PanelScreen], _ id: CGDirectDisplayID?) -> CGDirectDisplayID? {
    let result = PanelEdge.right.place(on: screens, display: id, size: size, inset: 12)!
    precondition(result.origin.x == (screens.count == 2 && id == 2 ? -382 : 498))
    return result.display
  }
  let tracked = right([primary, second], 2)
  let fallback = right([primary], tracked)
  precondition(fallback == 1 && right([primary, second], fallback) == 1)
}

extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    checkPanelPlacement()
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
    registry.applyAppSchemeToAllWindows(2)
    key(.keyDown)
    until("show") { panels().count == 1 }
    let panel = panels()[0]
    let work = panel.screen!.visibleFrame
    func checkSize(_ width: CGFloat) {
      precondition(panel.frame.size == NSSize(width: width, height: 48))
      precondition(work.maxX - panel.frame.maxX == 12, "right inset at \(width)")
      precondition(abs(work.midY - panel.frame.midY) <= 0.5)
    }
    checkSize(200)
    precondition(window.screen == nil || panel.screen == window.screen)
    panel.setContentSize(NSSize(width: 300, height: 48))
    checkSize(300)
    NotificationCenter.default.post(name: NSWindow.willMoveNotification, object: panel)
    panel.setFrameOrigin(work.origin)
    NotificationCenter.default.post(
      name: NSApplication.didChangeScreenParametersNotification, object: NSApp)
    checkSize(300)
    panel.setContentSize(NSSize(width: 200, height: 48))
    checkSize(200)
    let child = panel.contentView!.subviews.first as! SessionView
    precondition(panel.styleMask == [.nonactivatingPanel] && !panel.isOpaque)
    precondition(panel.backgroundColor.alphaComponent == 0 && panel.alphaValue == 1)
    precondition(panel.level == .statusBar && !panel.hidesOnDeactivate)
    precondition(
      panel.collectionBehavior.isSuperset(of: [.canJoinAllSpaces, .fullScreenAuxiliary]))
    checkFocus()
    precondition(child.appearance?.name == .darkAqua)
    registry.applyAppSchemeToAllWindows(1)
    precondition(child.appearance?.name == .aqua)
    var provider: ExactModule!
    AppModuleHost.attached(to: host)!.forEachModule { provider = $0 }
    let moduleType = type(of: provider!)
    let factory = moduleType.views["route-panel"]!
    func second(_ view: SessionView) throws -> ExactNativeInstance {
      try factory.create(
        module: AppModuleHost.owned(by: view).module(moduleType)!,
        props: ["panelName": "meter", "route": "/hud/one"],
        events: ExactNativeEvents(emit: { _, _ in }, onIntrinsicSize: { _ in }))
    }
    do {
      _ = try second(host)
      preconditionFailure("duplicate name")
    } catch {
      precondition((error as NSError).domain == "route-panel")
    }
    let other = try! second(ordinary.sessionView!)
    precondition(panels().count == 2)
    let utility = panels().first { $0 !== panel }!
    func attach(_ edge: String, chrome: String = "utility", route: String = "/hud/one") throws {
      try other.setProps([
        "panelName": "meter", "route": route, "chrome": chrome, "anchor": edge, "anchorInset": "12",
      ])
    }
    let area = utility.screen!.visibleFrame
    try! attach("top-left")
    precondition(utility.frame.minX == area.minX + 12 && utility.frame.maxY == area.maxY - 12)
    for chrome in ["clear", "utility"] {
      try! attach("top-left", chrome: chrome)
      precondition(utility.frame.maxY == area.maxY - 12)
    }
    let drag = PanelDrag(frame: utility.contentView!.bounds)
    utility.contentView!.subviews.first!.addSubview(drag)
    for type: NSEvent.EventType in [.leftMouseDown, .leftMouseDragged, .leftMouseUp] {
      NSApp.sendEvent(
        NSEvent.mouseEvent(
          with: type, location: NSPoint(x: 30, y: 20), modifierFlags: [],
          timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: utility.windowNumber,
          context: nil, eventNumber: 1, clickCount: 1, pressure: 1)!)
    }
    drag.removeFromSuperview()
    utility.setFrameOrigin(NSPoint(x: area.midX, y: area.midY.rounded()))
    let dropped = utility.frame.origin
    try! attach("top-left", route: "/hud/two")
    utility.setContentSize(NSSize(width: 300, height: 48))
    precondition(utility.frame.origin == dropped)
    try! attach("none")
    precondition(utility.frame.origin == dropped)
    try! attach("top-left")
    precondition(utility.frame.minX == area.minX + 12 && utility.frame.maxY == area.maxY - 12)
    try! attach("bottom-right")
    precondition(utility.frame.maxX == area.maxX - 12 && utility.frame.minY == area.minY + 12)
    do {
      try attach("middle")
      preconditionFailure("unknown anchor")
    } catch {
      precondition((error as NSError).domain == "route-panel")
    }
    precondition(
      checkEmbeddedRoutes(ordinary.sessionView!, epoch: exact_app_auth_epoch(appHandle) + 1))
    precondition(panels() == [panel])
    other.destroy()
    precondition(panels() == [panel])

    let box = NSView(frame: child.bounds)
    func request(_ phase: String) {
      try! provider.context.setRoute("/hud/\(phase)", in: box)
    }
    request("one")
    let rapid = box.subviews.first as! SessionView
    func roundTrip(_ width: CGFloat) {
      let revision = rapid.snapshot?.header.revision ?? 0
      request("two")
      request("one")
      // A return to the same scene can publish no changes. Queue a distinct
      // viewport after the opens so the worker has a frame to acknowledge.
      rapid.setFrameSize(NSSize(width: width, height: 80))
      rapid.layout()
      until("A, B, A at width \(width)") {
        rapid.take()
        return (rapid.snapshot?.header.revision ?? 0) > revision
          && stringBytes { exact_session_url(rapid.session, $0) } == "/hud/one"
      }
    }
    roundTrip(260)
    roundTrip(320)
    try! provider.context.setRoute(nil, in: box)
    key(.keyDown, repeatKey: true)
    press("change")
    until("update") { stringBytes { exact_session_url(child.session, $0) } == "/hud/two" }
    precondition(panels() == [panel])
    checkSize(300)
    child.layoutSubtreeIfNeeded()
    let bitmap = child.bitmapImageRepForCachingDisplay(in: child.bounds)!
    child.cacheDisplay(in: child.bounds, to: bitmap)
    precondition(bitmap.colorAt(x: 0, y: 0)!.alphaComponent == 0)
    precondition(
      bitmap.colorAt(x: bitmap.pixelsWide / 2, y: bitmap.pixelsHigh / 2)!.alphaComponent == 1)
    let finish = child.testIds.first { $0.value == "finish" }!.key
    precondition(child.performAccessiblePress(finish))
    until("close") { !panel.isVisible && child.retired }
    precondition(panel.contentView!.subviews.isEmpty)
    press("change")
    until("show again") { panels() == [panel] }
    checkSize(200)
    let replacement = panel.contentView!.subviews.first as! SessionView
    precondition(replacement !== child && !replacement.retired)
    key(.keyUp)
    key(.keyUp)
    until("dismiss") { panels().isEmpty && replacement.retired }
    checkFocus()
    press("notice")
    until("notice") { panels().count == 1 }
    let notice = panels()[0]
    precondition(notice.styleMask.contains(.utilityWindow) && notice.level == .floating)
    until("timer") { !notice.isVisible }
    checkFocus()
  }
}
