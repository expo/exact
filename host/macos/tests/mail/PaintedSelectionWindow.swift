extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    let host = sessionView!
    let window = window!
    func find(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func view(_ name: String) -> SceneTextView { host.views[find(name)!] as! SceneTextView }
    // `precondition` says nothing in a release build.
    func check(_ ok: Bool, _ what: @autoclosure () -> String, line: Int = #line) {
      if !ok { fatalError("line \(line): \(what())") }
    }
    func turn() { _ = RunLoop.main.run(mode: .default, before: Date(timeIntervalSinceNow: 0.05)) }
    func until(_ what: String, _ done: () -> Bool) {
      let deadline = Date().addingTimeInterval(10)
      while !done() {
        check(Date() < deadline, "waiting for \(what)")
        turn()
      }
    }
    until("the paragraphs") { find("replace") != nil }
    window.alphaValue = 0
    window.makeKeyAndOrderFront(nil)
    window.becomeKey()
    window.layoutIfNeeded()

    let board = NSPasteboard.withUniqueName()
    let general = class_getClassMethod(NSPasteboard.self, #selector(getter: NSPasteboard.general))!
    let isolated: @convention(block) (AnyObject) -> NSPasteboard = { _ in board }
    let original = method_setImplementation(general, imp_implementationWithBlock(isolated))
    defer {
      imp_removeBlock(method_setImplementation(general, original))
      board.releaseGlobally()
    }
    func copied() -> String {
      board.clearContents()
      window.firstResponder?.tryToPerform(#selector(NSText.copy(_:)), with: nil)
      return board.string(forType: .string) ?? ""
    }
    func expect(_ found: String, _ wanted: String, _ what: String) {
      check(found == wanted, "\(what): \(found.debugDescription), not \(wanted.debugDescription)")
    }
    func event(_ type: NSEvent.EventType, _ at: NSPoint, _ count: Int = 1, shift: Bool = false)
      -> NSEvent
    {
      NSEvent.mouseEvent(
        with: type, location: at, modifierFlags: shift ? .shift : [],
        timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
        context: nil, eventNumber: 1, clickCount: count, pressure: 1)!
    }
    /// The middle of a character, or the edge before it.
    func place(_ name: String, _ index: Int, edge: Bool = false) -> NSPoint {
      let text = view(name)
      let box = text.boxes(of: NSRange(location: index, length: 1))[0]
      return text.convert(NSPoint(x: edge ? box.minX + 0.5 : box.midX, y: box.midY), to: nil)
    }
    /// AppKit gives the later clicks of a series to the view that had the first.
    func press(_ at: NSPoint, count: Int = 1, to end: NSPoint? = nil, shift: Bool = false) {
      let stop = end ?? at
      for click in 1...count {
        NSApp.postEvent(event(.leftMouseUp, stop, click), atStart: true)
        if end != nil { NSApp.postEvent(event(.leftMouseDragged, stop, click), atStart: true) }
        if let down = host.monitorInput(event(.leftMouseDown, at, click, shift: shift)) {
          window.sendEvent(down)
        }
      }
    }
    func picture(_ text: SceneTextView) -> CGImage {
      text.displayIfNeeded()
      text.updateLayer(allowDefer: false)
      return text.layer!.contents as! CGImage
    }
    func bytes(_ image: CGImage) -> Data { image.dataProvider!.data! as Data }

    // Nothing at rest, and each character's box holds the character that a point in it finds.
    for name in ["plain", "styled", "code", "mixed", "centred", "first", "second"] {
      let text = view(name)
      check(MacParagraph.reader(text) == nil, "\(name) has a text view")
      check(host.contentHit(at: place(name, 1), in: window.contentView) === text, name)
      let drawn = text.readerText(text.label!)
      let string = drawn.string as NSString
      // A sign that holds the room beside a run is no letter.
      let room = NSAttributedString.Key("ExactRunRoom")
      for i in 0..<string.length
      where string.character(at: i) > 32
        && drawn.attribute(room, at: i, effectiveRange: nil) == nil
      {
        guard let box = text.boxes(of: NSRange(location: i, length: 1)).first else {
          fatalError("\(name) has no box at \(i)")
        }
        let ends = [box.minX + 0.3, box.maxX - 0.3].map {
          text.insertion(at: CGPoint(x: $0, y: box.midY))
        }.sorted()
        let found = atomSource(
          drawn, NSRange(location: ends[0], length: ends[1] - ends[0]))
        check(
          found == string.substring(with: NSRange(location: i, length: 1)),
          "\(name) \(i): \(ends) \(box)")
      }
    }
    check(host.editorData.pageReader == nil, "a reader at rest")

    // A press moves no letter.
    for (name, word) in [("plain", "Select"), ("styled", "Some"), ("code", "let")] {
      let text = view(name)
      let before = picture(text)
      press(place(name, 1), count: 2)
      expect(copied(), word, "a double click in \(name)")
      check(bytes(picture(text)) != bytes(before), "\(name) shows no selection")
      host.editorData.pageReader!.clear()
      check(bytes(picture(text)) == bytes(before), "\(name) moved")
    }
    press(place("plain", 7), count: 3)
    expect(copied(), view("plain").label!.text, "a triple click")
    press(place("plain", 7, edge: true), to: place("plain", 12, edge: true))
    expect(copied(), "these", "a drag")
    press(place("plain", 18, edge: true), shift: true)
    expect(copied(), "these words", "a Shift-click")
    window.firstResponder!.tryToPerform(
      #selector(NSResponder.moveLeftAndModifySelection(_:)), with: nil)
    // AppKit gives a selection of the pointer its direction at the first key.
    expect(copied(), " these words", "Shift with an arrow")

    // One selection through a group, in both directions.
    press(place("first", 4, edge: true), to: place("second", 10, edge: true))
    expect(copied(), "first paragraph.\n\nThe second", "a drag through a group")
    check(!view("plain").paintsSelection && view("first").paintsSelection, "the group")
    press(place("second", 10, edge: true), to: place("first", 4, edge: true))
    expect(copied(), "first paragraph.\n\nThe second", "a drag back")
    window.firstResponder!.tryToPerform(#selector(NSResponder.selectAll(_:)), with: nil)
    expect(copied(), "The first paragraph.\n\nThe second paragraph.", "Select All")

    // The system menu is for the word under it, or for the selection.
    let menu = view("styled").menu(for: event(.rightMouseDown, place("styled", 6)))
    guard let copy = menu?.items.first(where: { $0.action == #selector(NSText.copy(_:)) }) else {
      fatalError("no Copy in \(menu?.items.map(\.title) ?? [])")
    }
    check(menu!.items.contains { $0.title.contains("bold") }, "\(menu!.items.map(\.title))")
    board.clearContents()
    NSApp.sendAction(copy.action!, to: window.firstResponder, from: copy)
    expect(board.string(forType: .string) ?? "", "bold", "Copy in the menu")

    // Assistive technology reads and sets the selection of a paragraph.
    let plain = view("plain")
    check(plain.isAccessibilityElement() && plain.accessibilityRole() == .staticText, "the role")
    plain.setAccessibilitySelectedTextRange(NSRange(location: 7, length: 5))
    expect(plain.accessibilitySelectedText() ?? "", "these", "a set selection")
    expect(copied(), "these", "Copy of a set selection")
    check(plain.accessibilityRange(forLine: 1).location > 0, "the second line")
    let frame = plain.accessibilityFrame(for: NSRange(location: 7, length: 5))
    check(frame.contains(window.convertPoint(toScreen: place("plain", 9))), "\(frame)")

    // Other words end the selection.
    check(host.performAccessiblePress(find("replace")!), "the press")
    until("the other words") { view("plain").label?.text == "Other words" }
    check(!plain.paintsSelection && copied().isEmpty, "a selection of replaced words")
    let fixed = view("fixed").frame
    check(
      !view("fixed").takesSelection(NSPoint(x: fixed.midX, y: fixed.midY)), "a fixed text")
  }
}
