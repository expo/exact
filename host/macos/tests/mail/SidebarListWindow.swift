extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView, macCoreOffMain == expectsWorker else {
      fatalError("missing window or wrong engine")
    }
    func view(_ name: String) -> NSView? {
      host.testIds.first { $0.value == name }.flatMap { host.views[$0.key] }
    }
    func row(_ deck: Int) -> SceneControlView { view("deck-\(deck)") as! SceneControlView }
    var page: String {
      let id = host.testIds.first { $0.value == "page" }?.key
      return id.flatMap { host.snapshot?.text($0) } ?? ""
    }
    func until(_ label: String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(15)
      while !ready() {
        if Date() > deadline { fatalError("\(label): page \(page)") }
        _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
    }
    func check(_ ok: Bool, _ label: String) {
      if !ok {
        fatalError("\(label): page \(page), focus \(String(describing: window.firstResponder))")
      }
    }
    func effects(_ root: NSView, _ material: NSVisualEffectView.Material) -> [NSVisualEffectView] {
      let own = (root as? NSVisualEffectView).map { $0.material == material ? [$0] : [] } ?? []
      return own + root.subviews.flatMap { effects($0, material) }
    }
    func selects(_ deck: Int) -> Bool {
      let plates = effects(host, .selection)
      return page == "\(deck)" && plates.count == 1 && plates[0].superview === row(deck).superview
        && plates[0].frame == row(deck).frame && row(deck).isAccessibilitySelected()
    }
    func click(_ row: SceneControlView) {
      let point = row.convert(NSPoint(x: row.bounds.midX, y: row.bounds.midY), to: nil)
      for type in [NSEvent.EventType.leftMouseDown, .leftMouseUp] {
        let event = NSEvent.mouseEvent(
          with: type, location: point, modifierFlags: [],
          timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
          context: nil, eventNumber: 1, clickCount: 1, pressure: 0)!
        if type == .leftMouseDown { row.mouseDown(with: event) } else { row.mouseUp(with: event) }
      }
    }
    func key(_ special: NSEvent.SpecialKey, _ code: UInt16, _ flags: NSEvent.ModifierFlags = []) {
      let characters = String(special.unicodeScalar)
      window.sendEvent(
        NSEvent.keyEvent(
          with: .keyDown, location: .zero, modifierFlags: flags,
          timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
          context: nil, characters: characters, charactersIgnoringModifiers: characters,
          isARepeat: false, keyCode: code)!)
    }
    func down(_ flags: NSEvent.ModifierFlags = []) { key(.downArrow, 125, flags) }
    func up(_ flags: NSEvent.ModifierFlags = []) { key(.upArrow, 126, flags) }

    until("the rows") { view("deck-0") != nil }
    // No event loop has run. If a key is the first to ask for events, AppKit can lock up.
    _ = NSApp.nextEvent(matching: .any, until: nil, inMode: .default, dequeue: false)
    window.becomeKey()
    window.setContentSize(NSSize(width: 900, height: 480))
    let list = view("decks") as! SceneScrollView
    until("the split") { list.frame.width == 260 }

    // The look of a source list.
    let backing = effects(host, .sidebar)
    check(backing.count == 1 && backing[0].frame.width == 260, "the material of the column")
    check(effects(host, .selection).isEmpty, "a selection without a page beside the list")
    let frame = row(0).convert(row(0).bounds, to: list)
    check(frame.height == 32 && frame.minX == 10 && frame.width == 240, "a row at \(frame)")
    check(view("chevron-0") == nil, "a disclosure in a sidebar")

    // A click selects and gives the list the keys, and each key opens the next row.
    click(row(2))
    until("click") { selects(2) }
    let plate = effects(host, .selection)[0]
    check(window.firstResponder === list.flippedDoc, "a click focuses the list")
    check(plate.isEmphasized == window.isKeyWindow, "the accent of a list with the keys")
    down()
    down()
    until("Down twice") { selects(4) }
    check(!row(2).isAccessibilitySelected(), "the old row stays selected")
    up()
    until("Up") { selects(3) }
    check(window.firstResponder === list.flippedDoc, "the page took the keys")
    up(.option)
    until("Option-Up") { selects(0) }
    up()
    down(.option)
    until("Option-Down") { selects(23) }
    let clip = list.contentView
    let shown = row(23).convert(row(23).bounds, to: clip)
    check(clip.bounds.minY > 0 && clip.bounds.contains(shown), "the last row is out of view")

    // The list is one stop of the Tab key, and its links are none.
    host.keyViewLoopDirty = true
    host.rebuildKeyViewLoopIfNeeded()
    var stops: [NSView] = []
    while let next = stops.last.map({ $0.nextKeyView }) ?? host.firstContentStop,
      !stops.contains(next)
    {
      stops.append(next)
    }
    check(stops.contains(list.flippedDoc), "the list is no stop")
    check(!stops.contains { ($0 as? SceneControlView)?.axRole == .link }, "a link is a stop")

    // The action row is no destination. Its sheet leaves the selection and the position.
    let offset = clip.bounds.minY
    down()
    check(host.performAccessiblePress((view("compose") as! SceneControlView).nodeId), "Compose")
    until("the sheet") { view("done") != nil }
    check(selects(23) && clip.bounds.minY == offset, "the list under the sheet")
    check(host.performAccessiblePress((view("done") as! SceneControlView).nodeId), "Done")
    until("the sheet closes") { view("done") == nil }
    check(selects(23) && clip.bounds.minY == offset, "the list after the sheet")

    // One column has no selection, and the same links push.
    window.setContentSize(NSSize(width: 500, height: 480))
    until("one column") { effects(host, .sidebar).isEmpty && effects(host, .selection).isEmpty }
    check(!row(23).isAccessibilitySelected(), "a selection in one column")
    window.setContentSize(NSSize(width: 900, height: 480))
    until("two columns again") { selects(23) }
  }
}
