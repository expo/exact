extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let main = window, let host = sessionView else { fatalError("missing window") }
    func find(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func view(_ name: String) -> NSView? { find(name).flatMap { host.views[$0] } }
    func wait(_ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(8)
      while !ready() {
        if Date() > deadline { fatalError("waiting for palette") }
        RunLoop.main.run(until: Date().addingTimeInterval(0.05))
      }
    }
    wait { view("open") != nil || view("query") != nil }
    if let open = find("open") {
      precondition(host.performAccessiblePress(open))
      wait { view("query")?.window != nil }
    }
    guard let window = view("query")?.window else { fatalError("missing field window") }
    func expect(_ value: String, _ name: String?, removed: Bool = false) {
      let deadline = Date().addingTimeInterval(5)
      while true {
        if let input = view("query") as? NSTextField,
          let field = NSAccessibility.unignoredDescendant(of: input) as? NSAccessibilityProtocol,
          field.accessibilityRole() == .comboBox,
          field.accessibilityValue() as? String == value,
          input.currentEditor() != nil, input.currentEditor() === window.firstResponder,
          field.isAccessibilityExpanded() == (name != nil || removed)
        {
          let list = field.accessibilityLinkedUIElements()?.first as? NSView
          let active = field.accessibilitySharedFocusElements()?.first as? NSView
          if let name {
            if let list, list === view("options"), list.accessibilityRole() == .list,
              let active, active === view("option-" + name),
              list.accessibilitySelectedChildren()?.first as? NSView === active
            {
              return
            }
          } else if removed {
            if let list, active == nil, view("option-Apple") == nil,
              list.accessibilitySelectedChildren()?.isEmpty == true
            {
              return
            }
          } else if list == nil && active == nil {
            return
          }
        }
        if Date() > deadline {
          let field =
            view("query").flatMap(NSAccessibility.unignoredDescendant) as? NSAccessibilityProtocol
          fatalError(
            "removed=\(removed) expected \(value) with \(name ?? "no option"), got \(String(describing: field?.accessibilityRole())) \(String(describing: field?.accessibilityValue())) \(String(describing: field?.accessibilityLinkedUIElements())) \(String(describing: field?.accessibilitySharedFocusElements()))"
          )
        }
        RunLoop.main.run(until: Date().addingTimeInterval(0.05))
      }
    }
    func type(_ value: String, _ code: UInt16) {
      window.sendEvent(
        NSEvent.keyEvent(
          with: .keyDown, location: .zero, modifierFlags: [],
          timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
          context: nil, characters: value, charactersIgnoringModifiers: value, isARepeat: false,
          keyCode: code)!)
    }
    if !window.isKeyWindow { window.becomeKey() }
    guard let field = view("query"), window.makeFirstResponder(field)
    else { fatalError("cannot focus query") }
    expect("", "Apricot")
    type("\u{f701}", 125)
    expect("", "Apple")
    type("\u{f700}", 126)
    expect("", "Apricot")
    type("p", 35)
    expect("p", "Apricot")
    type("l", 37)
    expect("pl", "Apple")
    if let reply = find("reply") {
      precondition(host.performAccessiblePress(reply))
      expect("pl", nil, removed: true)
    }
    type("\u{1b}", 53)
    expect("pl", nil)
    let stale = host.comboboxes.nodes.filter { host.snapshot!.node($0) == nil }
    if !stale.isEmpty { fatalError("removed suggestions remain indexed: \(stale)") }
    type("\u{f701}", 125)
    expect("pl", "Plum")
    type("\r", 36)
    expect("Plum", nil)
    if find("open") != nil {
      type("\u{1b}", 53)
      wait { appOpenDialogsCount(host) == 0 }
    }
    main.orderOut(nil)
  }
}
