extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    guard let host = sessionView else { fatalError("missing app") }
    func until(_ label: String, _ ready: () -> Bool) {
      let limit = Date(timeIntervalSinceNow: 10)
      while !ready() {
        if Date() > limit { fatalError(label) }
        _ = RunLoop.main.run(mode: .default, before: Date(timeIntervalSinceNow: 0.01))
      }
    }
    func press(_ name: String) {
      guard let id = host.nodeByTestId(name), host.performAccessiblePress(id) else {
        fatalError("cannot press \(name)")
      }
    }
    until("the first page") { host.nodeByTestId("kept-off") != nil }
    press("settings")
    until("the second page") { host.nodeByTestId("load") != nil }
    press("load")
    until("a change under the second page") { host.nodeByTestId("late-off") != nil }
    for group in ["kept", "late"] {
      let button = host.nodeByTestId("\(group)-button")!
      precondition(!host.performAccessiblePress(button, shortcut: true), "covered shortcut")
      precondition(!host.performAccessiblePress(button), "covered accessibility press")
      for kind in ["select", "switch", "checkbox", "slider", "date", "time", "both"] {
        let name = "\(group)-\(kind)"
        let id = host.nodeByTestId(name)!
        let view = host.views[id]!
        let control = macFocusTargetView(view) as! NSControl
        let element: NSAccessibilityProtocol = control.cell ?? control
        precondition(control.isEnabled && view.alphaValue == 1, "dimmed \(name)")
        precondition(!element.isAccessibilityElement(), "exposed \(name)")
        precondition(control.refusesFirstResponder, "focusable \(name)")
      }
    }
    press("back")
    until("the return") { host.nodeByTestId("load") == nil }

    var dead: [String] = []
    let names = [
      "select", "switch", "checkbox", "slider", "date", "time", "both", "field", "area", "button",
      "box", "tabs", "off",
    ]
    for name in ["kept", "late"].flatMap({ group in names.map { "\(group)-\($0)" } }) {
      guard let id = host.nodeByTestId(name), let view = host.views[id] else {
        fatalError("missing \(name)")
      }
      let target =
        MacTabStrip.inGroup(view) ?? macFocusTargetView((view as? MacFormView)?.control ?? view)
      let element: NSAccessibilityProtocol = (target as? NSControl)?.cell ?? target
      let works =
        (target as? NSControl)?.isEnabled ?? (target as? NSTextView)?.isEditable
        ?? !(target as! SceneBoxView).isDisabled
      let off = name.hasSuffix("off")
      if works == off || (view.alphaValue == 1) == off || !element.isAccessibilityElement() {
        dead.append("\(name) works \(works), alpha \(view.alphaValue)")
      }
      if let menu = target as? NSPopUpButton,
        menu.itemArray.map(\.isEnabled) != [true, true, false]
      {
        dead.append("\(name) offers \(menu.itemArray.filter(\.isEnabled).map(\.title))")
      }
      if let strip = target as? MacTabStrip, !strip.isEnabled(forSegment: 1) {
        dead.append("\(name) keeps a tab off")
      }
    }
    guard dead.isEmpty else {
      FileHandle.standardError.write(Data(dead.joined(separator: "\n").utf8))
      exit(1)
    }
  }
}
