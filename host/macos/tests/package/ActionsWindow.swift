extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fatalError("Missing actions window") }
    defer { window.orderOut(nil) }
    func wait(_ message: String, _ ready: () -> Bool) {
      let end = Date().addingTimeInterval(15)
      while true {
        window.layoutIfNeeded()
        if ready() { return }
        if Date() >= end {
          fatalError(
            "\(message) host \(host.bounds) controls \(controls().map { [String(describing: $0.frame), $0.title, String(describing: $0.superview?.frame)] })"
          )
        }
        RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
    }
    func controls() -> [NSButton] {
      host.views.values.compactMap { ($0 as? SceneNativeViewContainer)?.instance?.view }
        .flatMap { $0.subviews.compactMap { $0 as? NSButton } }
    }
    let full = ["Beaucoup trop difficile", "Trop facile"]
    let compact = ["Trop\ndifficile", "Trop\nfacile"]
    wait("Missing actions") { controls().map(\.title) == full }
    let buttons = controls()
    let sizes = buttons.map { $0.intrinsicContentSize }
    let slot = sizes[0].width
    precondition(sizes[1].width < slot - 1)
    let nextID = host.testIds.first { $0.value == "next" }!.key
    let next = host.views[nextID]!
    func tab(_ target: NSView, back: Bool = false) {
      let key = back ? "\u{19}" : "\t"
      window.sendEvent(
        NSEvent.keyEvent(
          with: .keyDown, location: .zero, modifierFlags: back ? .shift : [],
          timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
          context: nil, characters: key, charactersIgnoringModifiers: key, isARepeat: false,
          keyCode: 48)!)
      guard window.firstResponder === target else {
        fatalError("Expected \(target), reached \(String(describing: window.firstResponder))")
      }
    }
    tab(buttons[0])
    tab(buttons[1])
    for width in [slot, slot - 1, slot + 10] {
      window.setContentSize(NSSize(width: width * 2 + 8, height: 300))
      let expected = width < slot ? compact : full
      wait("Wrong alternatives at \(width)") {
        buttons[0].bounds.width == width && buttons.map(\.title) == expected
          && buttons[0].superview?.bounds.height == buttons[0].bounds.height
      }
      precondition(window.firstResponder === buttons[1] && controls() == buttons)
      for (i, button) in buttons.enumerated() {
        precondition(
          button.cell?.isAccessibilityElement() == true
            && button.cell?.accessibilityRole() == .button)
        precondition(button.cell?.accessibilityLabel() == full[i])
        precondition(button.bounds.width == width && button.intrinsicContentSize.width <= width)
        precondition(button.bounds.height >= button.intrinsicContentSize.height)
      }
      if width < slot {
        precondition(buttons[1].bounds.height > sizes[1].height)
        let picked = host.testIds.first { $0.value == "picked" }!.key
        for (button, id) in zip(buttons, ["hard", "easy"]) {
          _ = button.cell?.accessibilityPerformPress()
          wait("Missing press") { host.snapshot?.text(picked) == id }
        }
      }
    }
    tab(next)
    for order in [[buttons[1], buttons[0]], [buttons[0]]] {
      precondition(host.performAccessiblePress(nextID))
      wait("Wrong order") { controls().sorted { $0.frame.minX < $1.frame.minX } == order }
      for button in order { tab(button) }
      tab(next)
      for button in order.reversed() { tab(button, back: true) }
      tab(next, back: true)
      let children = buttons[0].superview!.accessibilityChildrenInNavigationOrder() as? [NSCell]
      precondition(children == order.compactMap(\.cell))
    }
    precondition(host.performAccessiblePress(nextID))
    wait("Row alone") { controls().count == 2 && controls().map(\.title) == full }
    let last = controls()[1]
    tab(buttons[0])
    tab(last)
    tab(buttons[0])
    tab(last, back: true)
  }
}
