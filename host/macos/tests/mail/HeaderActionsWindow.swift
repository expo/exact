extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fatalError("missing window") }
    func wait(_ step: String, until ready: () -> Bool) {
      let end = Date().addingTimeInterval(10)
      while !ready() {
        if Date() > end {
          fatalError("\(step), toolbar \(window.toolbar?.items.map(\.label) ?? [])")
        }
        RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
    }
    func control<T: NSControl>(_ view: NSView?, _ type: T.Type, _ name: String? = nil) -> T? {
      guard let view, !view.isHidden else { return nil }
      if let match = view as? T, (match as? NSPopUpButton)?.title == name { return match }
      for child in view.subviews {
        if let match = control(child, type, name) { return match }
      }
      return nil
    }
    func strip() -> NSSegmentedControl? {
      control(window.contentView?.superview, NSSegmentedControl.self)
    }
    func compact(_ name: String = "Text size") -> NSPopUpButton? {
      control(window.contentView?.superview, NSPopUpButton.self, name)
    }
    func group() -> NSToolbarItemGroup? {
      window.toolbar?.items.first as? NSToolbarItemGroup
    }
    window.setContentSize(NSSize(width: 900, height: 500))
    wait("header") { window.toolbar?.items.isEmpty == false }
    guard let initial = group(), initial.label == "Text size", initial.selectionMode == .momentary,
      initial.subitems.map(\.label) == ["Smaller", "Reset", "Larger"],
      let result = host.testIds.first(where: { $0.value == "result" })?.key
    else { fatalError("expected Text size, got \(window.toolbar!.items.map(\.label))") }
    wait("expanded group") { strip()?.segmentCount == 3 }
    guard let zoom = compact("Zoom"), !zoom.isEnabled, zoom.itemTitles == ["Reduce", "Default"],
      let buttons = strip(), !buttons.isEnabled(forSegment: 0),
      let cells = buttons.cell?.accessibilityChildren() as? [NSAccessibilityProtocol]
    else { fatalError("expected disabled Zoom and Smaller") }
    guard initial.visibilityPriority == .high,
      buttons.image(forSegment: 0) != nil, buttons.image(forSegment: 2) != nil
    else { fatalError("group lost priority or symbols") }
    if buttons.toolTip(forSegment: 0) != "Smaller"
      || initial.menuFormRepresentation?.submenu?.items.first?.toolTip != "Smaller"
    {
      fatalError("missing Smaller tooltip")
    }
    _ = cells[1].accessibilityPerformPress()
    wait("one reset") { host.snapshot?.text(result) == "12/1" }
    guard buttons.selectedSegment == -1, !initial.isSelected(at: 1) else {
      fatalError("Reset stayed selected")
    }
    // Find the width at which AppKit switches controls before the item overflows.
    for width in stride(from: 800, through: 200, by: -20) {
      window.setContentSize(NSSize(width: width, height: 500))
      window.layoutIfNeeded()
      if compact()?.numberOfItems == 3 { break }
    }
    guard let menu = compact(), menu.title == "Text size",
      menu.itemTitles == ["Smaller", "Reset", "Larger"], menu.item(at: 0)?.isEnabled == false
    else { fatalError("no compact menu or Smaller enabled") }
    menu.selectItem(at: 1)
    guard menu.sendAction(menu.action, to: menu.target) else { fatalError("compact Reset") }
    wait("compact reset") { host.snapshot?.text(result) == "12/2" }
    window.setContentSize(NSSize(width: 130, height: 500))
    wait("overflow") { group()?.isVisible == false }
    guard let overflow = group()?.menuFormRepresentation?.submenu,
      overflow.items.map({ $0.image != nil }) == [true, false, true],
      overflow.items.map(\.isEnabled) == [false, true, true]
    else { fatalError("overflow commands") }
    overflow.performActionForItem(at: 1)
    wait("overflow reset") { host.snapshot?.text(result) == "12/3" }
    overflow.performActionForItem(at: 2)
    wait("larger") { host.snapshot?.text(result) == "13/3" }
    window.setContentSize(NSSize(width: 900, height: 500))
    wait("expanded again") { strip()?.isEnabled(forSegment: 0) == true }
    guard let updated = compact("Zoom"), updated.isEnabled,
      updated.itemTitles == ["Reduce", "Restore"]
    else { fatalError("compact group did not update") }
    overflow.performActionForItem(at: 1)
    updated.selectItem(at: 1)
    guard updated.sendAction(updated.action, to: updated.target) else { fatalError("Restore") }
    wait("only the live menu resets") { host.snapshot?.text(result) == "12/4" }

    guard let change = host.testIds.first(where: { $0.value == "change" })?.key else {
      fatalError("missing change action")
    }
    window.setContentSize(NSSize(width: 1400, height: 500))
    for step in 1...7 {
      _ = host.performAccessiblePress(change)
      let items = window.toolbar?.items ?? []
      let names = step.isMultiple(of: 2) ? ["A", "B"] : ["Size"]
      guard items.first(where: { $0.label == "Options" })?.view is MacToolbarMenuButton,
        items.dropFirst(4).map(\.label) == names + [
          "Home", "Keep", "Press", "Tools", "Sync", "Stop",
        ]
      else {
        fatalError("step \(step) expected \(names), saw \(items.map(\.label))")
      }
    }
    let items = window.toolbar?.items ?? []
    guard let sync = items.first(where: { $0.label == "Sync" })?.view as? NSButton,
      sync.accessibilityValue() as? String == "Syncing"
    else { fatalError("lost spinner") }
    guard let tools = items.first(where: { $0.label == "Tools" })?.menuFormRepresentation?.submenu
    else { fatalError("missing Tools") }
    tools.performActionForItem(at: 0)
    guard let picker = host.sharing.picker, let content = window.contentView else {
      fatalError("missing picker")
    }
    let edge = content.convert(picker.rect, to: nil)
    guard picker.source === content, edge.maxX == window.contentLayoutRect.maxX,
      edge.maxY == window.contentLayoutRect.maxY
    else { fatalError("Share opened at \(edge)") }
    host.sharing.sharingServicePicker(picker, didChoose: nil)
    tools.performActionForItem(at: 1)
    if appOpenDialogsCount(host) != 1 { fatalError("Tips did not open") }
  }
}
