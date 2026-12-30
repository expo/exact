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

/// The View menu, and the window that has the keys.
@MainActor private final class PaneMenu {
  let menu: NSMenu
  private var key: NSWindow

  // AppKit gives the keys to a window of the active app alone, and this process can start in the
  // background. The menu bar looks for its target in the window that these getters name.
  init(_ window: NSWindow) {
    let toggle = #selector(NSSplitViewController.toggleSidebar(_:))
    let menus = NSApp.mainMenu!.items.compactMap(\.submenu)
    menu = menus.first { $0.items.contains { $0.action == toggle } }!
    key = window
    let holds: @convention(block) (AnyObject) -> Bool = { $0 === self.key }
    for getter in [
      #selector(getter: NSWindow.isKeyWindow), #selector(getter: NSWindow.isMainWindow),
    ] {
      class_replaceMethod(ExactWindow.self, getter, imp_implementationWithBlock(holds), "B@:")
    }
    let named: @convention(block) (AnyObject) -> NSWindow? = { _ in self.key }
    for getter in [
      #selector(getter: NSApplication.keyWindow), #selector(getter: NSApplication.mainWindow),
    ] {
      class_replaceMethod(NSApplication.self, getter, imp_implementationWithBlock(named), "@@:")
    }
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
    expect(command() != "none", "the menu has no shortcut")
    toggle()
  }

  func toggle() {
    menu.update()
    let action = #selector(NSSplitViewController.toggleSidebar(_:))
    menu.performActionForItem(at: menu.indexOfItem(withTarget: nil, andAction: action))
  }
}

extension PaneChecks {
  var bar: NSToolbar? { window.toolbar }
  var items: [NSToolbarItem] { bar?.items ?? [] }
  var toggle: NSToolbarItem? { items.first { $0.itemIdentifier == .toggleSidebar } }
  var detail: NSView? {
    host.snapshot?.entries.last.flatMap { host.views[$0.node] }
  }
  var report: String {
    let frames = items.map { item in
      "\(item.label) \(item.isEnabled) \(String(describing: item.view.map { $0.convert($0.bounds, to: nil) }))"
    }
    return
      "\(window.title), \(frames), page \(host.frame), detail \(String(describing: detail?.frame))"
  }

  func checkEdge(_ x: CGFloat, line: Int = #line) {
    func aligned() -> Bool {
      window.layoutIfNeeded()
      guard let toggle, toggle.isEnabled, let button = toggle.view,
        let divider = items.dropFirst().first as? NSTrackingSeparatorToolbarItem,
        let detail, bar?.visibleItems?.contains(toggle) == true
      else { return false }
      let edge = detail.convert(detail.bounds, to: nil).minX
      let control = button.convert(button.bounds, to: nil)
      return divider.itemIdentifier == .sidebarTrackingSeparator && edge == x
        && (x == 0 || control.maxX <= x) && control.width > 0
    }
    expect(aligned(), "at \(x) \(report)", line: line)
  }

  func toggleSidebar() {
    _ = toggle?.view?.accessibilityPerformPress()
  }

  func drag(to x: CGFloat) {
    var stops: [NSView] = []
    host.routeDividers.appendStops(to: &stops, in: window)
    expect(stops.count == 1, "expected one divider, got \(stops.count)")
    let divider = stops[0]
    let box = divider.convert(divider.bounds, to: nil)
    func mouse(_ type: NSEvent.EventType, _ x: CGFloat) -> NSEvent {
      NSEvent.mouseEvent(
        with: type, location: NSPoint(x: x, y: box.midY), modifierFlags: [],
        timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
        context: nil, eventNumber: 1, clickCount: 1, pressure: 1)!
    }
    divider.mouseDown(with: mouse(.leftMouseDown, box.midX))
    divider.mouseDragged(with: mouse(.leftMouseDragged, x))
    divider.mouseUp(with: mouse(.leftMouseUp, x))
  }
}
