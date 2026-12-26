extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView, macCoreOffMain == expectsWorker else {
      fatalError("missing window or wrong engine")
    }
    func find(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func text(_ name: String) -> String { find(name).flatMap { host.snapshot?.text($0) } ?? "" }
    func scroll(_ name: String) -> SceneScrollView {
      host.views[find(name)!] as! SceneScrollView
    }
    func until(_ label: String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(15)
      while !ready() {
        if Date() > deadline {
          fatalError("\(label): \(text("selected")) / \(text("destination"))")
        }
        RunLoop.main.run(until: Date().addingTimeInterval(0.01))
      }
    }
    func shows(_ row: String, in list: SceneScrollView) -> Bool {
      guard let view = find(row).flatMap({ host.views[$0] }) else { return false }
      let frame = view.convert(view.bounds, to: list.contentView)
      return list.contentView.bounds.insetBy(dx: -1, dy: -1).contains(frame)
    }
    func click(_ name: String, _ flags: NSEvent.ModifierFlags = []) {
      let row = host.views[find(name)!] as! SceneControlView
      let point = row.convert(NSPoint(x: row.bounds.midX, y: row.bounds.midY), to: nil)
      for type in [NSEvent.EventType.leftMouseDown, .leftMouseUp] {
        let event = NSEvent.mouseEvent(
          with: type, location: point, modifierFlags: flags,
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
    // What Edit > Select All sends to the first responder.
    func selectAll() -> Bool {
      window.firstResponder!.tryToPerform(#selector(NSResponder.selectAll(_:)), with: nil)
    }

    until("the rows") { find("A") != nil && find("deck-0") != nil }
    // No event loop has run. If a key is the first to ask for events, AppKit can lock up.
    _ = NSApp.nextEvent(matching: .any, until: nil, inMode: .default, dequeue: false)
    window.becomeKey()
    let (cards, decks) = (scroll("cards"), scroll("decks"))
    until("cards \(cards.frame), decks \(decks.frame)") { decks.frame.height == 144 }

    click("A")
    until("click A") { text("selected") == "A" }
    precondition(window.firstResponder === cards, "\(String(describing: window.firstResponder))")
    down(.shift)
    until("Shift-Down leaves out B") { text("selected") == "A,C" }
    until("C is in view") { shows("C", in: cards) }
    up(.shift)
    until("Shift-Up goes back to A") { text("selected") == "A" && shows("A", in: cards) }
    down()
    until("Down") { text("selected") == "C" && shows("C", in: cards) }
    let offset = cards.contentView.bounds.minY
    precondition(selectAll())
    until("Select All") { text("selected") == "A,C,D,E" }
    precondition(cards.contentView.bounds.minY == offset)
    up(.shift)
    until("Shift-Up after Select All") { text("selected") == "A,C,D" }

    // The search field keeps its keys, also after the list had the focus.
    let search = macFocusTargetView(host.views[find("search")!]!)
    precondition(window.makeFirstResponder(search))
    guard let editor = window.firstResponder as? NSTextView else { fatalError("no editor") }
    precondition(selectAll() && editor.selectedRange() == NSRange(location: 0, length: 5))
    down()
    RunLoop.main.run(until: Date().addingTimeInterval(0.3))
    precondition(text("selected") == "A,C,D")

    // Tab goes from the field to each list, and out of the second one.
    key(.tab, 48)
    precondition(window.firstResponder === cards, "\(String(describing: window.firstResponder))")
    key(.tab, 48)
    precondition(window.firstResponder === decks, "\(String(describing: window.firstResponder))")
    key(.tab, 48)
    precondition(window.firstResponder !== decks)
    precondition(window.makeFirstResponder(decks))

    // One optional key is a single selection.
    down()
    until("the first deck") { text("destination") == "0" }
    for deck in 1...5 {
      down(deck == 3 ? .shift : [])
      until("deck \(deck)") {
        text("destination") == "\(deck)" && shows("deck-\(deck)", in: decks)
      }
    }
    precondition(selectAll())
    let selected = { (deck: Int) in
      (host.views[find("deck-\(deck)")!] as! SceneControlView).isAccessibilitySelected()
    }
    precondition(selected(5) && !selected(4))
    click("deck-4", .shift)
    until("Shift-click") { text("destination") == "4" && selected(4) && !selected(5) }
    // The other keys of a table only scroll.
    key(.end, 119)
    until("End") { shows("deck-39", in: decks) }
    key(.home, 115)
    until("Home") { shows("deck-0", in: decks) }
    key(.pageDown, 121)
    until("Page Down") { !shows("deck-0", in: decks) && !shows("deck-39", in: decks) }
    precondition(text("destination") == "4")
    key(.home, 115)
    until("Home") { shows("deck-0", in: decks) }
    up()
    until("Up from a deck that is out of view") {
      text("destination") == "3" && shows("deck-3", in: decks)
    }
    click("deck-3", .command)
    until("Command-click clears") { text("destination") == "-" }
  }
}
