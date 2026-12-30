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
    func container(_ name: String) -> SceneNativeViewContainer? {
      guard let id = host.testIds.first(where: { $0.value == name })?.key else { return nil }
      return host.views[id] as? SceneNativeViewContainer
    }
    func controls(_ name: String = "row") -> [NSButton] {
      container(name)?.instance?.view.subviews.compactMap { $0 as? NSButton } ?? []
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
    let frames = buttons.map(\.frame)
    precondition(host.performAccessiblePress(nextID))
    wait("First action still enabled") { !buttons[0].isEnabled }
    precondition(buttons.map(\.frame) == frames && buttons[1].isEnabled)
    precondition(buttons[0].cell?.isAccessibilityEnabled() == false)
    precondition(!buttons[0].canBecomeKeyView)
    precondition(window.firstResponder === buttons[1])
    tab(next)
    precondition(host.traverseContent(from: next, forward: true))
    precondition(window.firstResponder === buttons[1])
    tab(next, back: true)
    tab(buttons[1], back: true)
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
        buttons[0].performClick(nil)
        _ = buttons[0].cell?.accessibilityPerformPress()
        _ = buttons[0].target?.perform(buttons[0].action!, with: buttons[0])
        precondition(host.performAccessiblePress(nextID))
        wait("First action still disabled") { buttons[0].isEnabled }
        precondition(window.firstResponder === buttons[1] && controls() == buttons)
        precondition(host.snapshot?.text(picked) == "")
        for (button, id) in zip(buttons, ["hard", "easy"]) {
          _ = button.cell?.accessibilityPerformPress()
          wait("Missing press") { host.snapshot?.text(picked) == id }
        }
      }
    }
    let aside = controls("aside")
    precondition(aside.count == 2 && window.makeFirstResponder(aside[0]))
    tab(buttons[1], back: true)
    host.rebuildKeyViewLoopIfNeeded()
    tab(buttons[0], back: true)
    tab(buttons[1])
    precondition(window.makeFirstResponder(aside[1]))
    tab(next)
    host.rebuildKeyViewLoopIfNeeded()
    precondition(aside[0].nextKeyView === aside[1] && aside[1].nextKeyView == nil)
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

    precondition(window.makeFirstResponder(aside[1]))
    tab(buttons[0])
    host.rebuildKeyViewLoopIfNeeded()
    precondition(aside[1].nextKeyView == nil)
    tab(last)

    let instance = container("row")!.instance!
    let a = #"{"id":"hard","disabled":false,"titles":["One"]}"#
    let b = #"{"id":"easy","disabled":false,"titles":["Two"]}"#
    func update(_ records: [String]) {
      try! instance.setProps(["items": "[" + records.joined(separator: ",") + "]", "spacing": "8"])
    }
    func replace(_ records: [String]) {
      update(records)
      host.rebuildKeyViewLoopIfNeeded()
    }
    let disabledA = a.replacingOccurrences(of: "false", with: "true")
    let disabledB = b.replacingOccurrences(of: "false", with: "true")
    let c = #"{"id":"again","disabled":false,"titles":["Three"]}"#
    for back in [false, true] {
      replace([a, b, c])
      let third = controls()[2]
      precondition(window.makeFirstResponder(last))
      update([a, disabledB, c])
      tab(back ? third : buttons[0], back: back)
      tab(back ? buttons[0] : third, back: back)
    }
    replace([a, b])
    for intermediate in [[disabledA, disabledB], [a, disabledB]] {
      update(intermediate)
      update([a, b])
      host.rebuildKeyViewLoopIfNeeded()
      precondition(last.nextKeyView === buttons[0] && buttons[0].previousKeyView === last)
    }
    for (records, enabled) in [([disabledA, b], last), ([a, disabledB], buttons[0])] {
      replace(records)
      precondition(host.firstContentStop === enabled && macModuleExit(enabled) === enabled)
      for back in [false, true] {
        precondition(window.makeFirstResponder(host))
        tab(enabled, back: back)
      }
    }
    replace([disabledA, disabledB])
    precondition(host.firstContentStop == nil && host.lastContentStop == nil)
    for forward in [true, false] {
      precondition(!host.traverseContent(from: host, forward: forward))
    }
    replace([b, a])
    precondition(window.makeFirstResponder(last))
    precondition(last.nextKeyView === buttons[0] && buttons[0].nextKeyView === last)
    tab(buttons[0])
    tab(last)
    replace([b])
    precondition(last.nextKeyView == nil)
    replace([])
    precondition(host.firstContentStop == nil)
    replace([b])
    let one = controls()[0]
    replace([b, a])
    let two = controls()[1]
    precondition(two.nextKeyView === one)
    one.title = "Unchanged"
    replace([b, a])
    precondition(one.title == "Unchanged")
    precondition(window.makeFirstResponder(one))
    tab(two)
    tab(one)
    one.refusesFirstResponder = true
    precondition(!one.canBecomeKeyView)
    one.refusesFirstResponder = false

    let row = instance.view
    row.frame.size.width = 208
    replace([
      #"{"id":"easy","disabled":false,"titles":["A very long word and a lot of words to wrap here"]}"#,
      a,
    ])
    let required = one.cell!.cellSize(forBounds: NSRect(x: 0, y: 0, width: 100, height: 10000))
    precondition(
      required.height > one.intrinsicContentSize.height && one.frame.height >= required.height)
    row.frame.size.width = 4
    row.layoutSubtreeIfNeeded()
    precondition(controls().allSatisfy { $0.frame.minX >= 0 && $0.frame.maxX <= 4 })
  }
}
