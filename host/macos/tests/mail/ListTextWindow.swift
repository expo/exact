extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    let host = sessionView!
    let window = window!
    func find(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func view(_ name: String, line: Int = #line) -> SceneTextView {
      guard let view = find(name).flatMap({ host.views[$0] }) as? SceneTextView else {
        fatalError("line \(line): no paragraph \(name)")
      }
      return view
    }
    // `precondition` says nothing in a release build.
    func check(_ ok: Bool, _ what: @autoclosure () -> String, line: Int = #line) {
      if !ok { fatalError("line \(line): \(what())") }
    }
    func turn() { _ = RunLoop.main.run(mode: .default, before: Date(timeIntervalSinceNow: 0.02)) }
    func until(_ what: String, _ done: () -> Bool) {
      let deadline = Date().addingTimeInterval(10)
      while !done() {
        check(Date() < deadline, "waiting for \(what)")
        turn()
      }
    }
    until("the rows") { find("words-1") != nil }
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
    func expect(_ found: String, _ wanted: String, _ what: String, line: Int = #line) {
      guard found != wanted else { return }
      let at = zip(found, wanted).prefix { $0 == $1 }.count
      func near(_ text: String) -> String { String(text.dropFirst(max(0, at - 30)).prefix(80)) }
      fatalError(
        "line \(line) \(what), at \(at) of \(found.count) and \(wanted.count): "
          + "\(near(found).debugDescription), not \(near(wanted).debugDescription)")
    }
    func event(_ type: NSEvent.EventType, _ at: NSPoint, shift: Bool = false) -> NSEvent {
      NSEvent.mouseEvent(
        with: type, location: at, modifierFlags: shift ? .shift : [],
        timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
        context: nil, eventNumber: 1, clickCount: 1, pressure: 1)!
    }
    func place(_ name: String, _ index: Int) -> NSPoint {
      let text = view(name)
      guard let box = text.boxes(of: NSRange(location: index, length: 1)).first else {
        fatalError("\(name) has no box at \(index)")
      }
      return text.convert(NSPoint(x: box.minX + 0.5, y: box.midY), to: nil)
    }
    func press(_ at: NSPoint, to end: NSPoint? = nil, shift: Bool = false) {
      NSApp.postEvent(event(.leftMouseUp, end ?? at), atStart: true)
      if let end { NSApp.postEvent(event(.leftMouseDragged, end), atStart: true) }
      if let down = host.monitorInput(event(.leftMouseDown, at, shift: shift)) {
        window.sendEvent(down)
      }
    }
    func words(_ row: Int) -> [String] {
      let first = "Row \(row) with words that are long enough to wrap onto a second line and code"
      return row % 7 == 3 ? [first, "let x = \(row)\n    let y = 2"] : [first]
    }
    func page(_ rows: Range<Int>) -> String { rows.flatMap(words).joined(separator: "\n\n") }
    guard let list = host.views[find("rows")!] as? NSScrollView else {
      fatalError("the list is a \(String(describing: host.views[find("rows")!]))")
    }
    func scroll(to y: CGFloat) {
      list.contentView.scroll(to: NSPoint(x: 0, y: y))
      list.reflectScrolledClipView(list.contentView)
    }
    /// A row whose paragraph is on the screen whole.
    func visible() -> Int {
      let row = (0..<301).first { row in
        guard find("words-\(row)") != nil else { return false }
        let text = view("words-\(row)")
        return list.bounds.insetBy(dx: 0, dy: 1).contains(list.convert(text.bounds, from: text))
      }
      guard let row else { fatalError("no row is on the screen") }
      return row
    }

    // The engine reads the same words for a mounted row as its paragraphs show.
    let owner = find("rows")!
    check(rowCount(host, owner) == 300, "\(rowCount(host, owner)) rows")
    for row in 0..<5 {
      let read = rowWords(host, owner, row..<row + 1)
      check(read == [words(row)], "the words of row \(row): \(String(describing: read))")
      check(view("words-\(row)").selectionWords == words(row)[0], "the paragraph of row \(row)")
      check(MacParagraph.reader(view("words-\(row)")) == nil, "row \(row) has a text view")
    }

    // From one row to another, through a scroller and past a text that is not selectable.
    press(place("words-2", 4), to: place("words-4", 5))
    expect(
      copied(), String(page(2..<4).dropFirst(4)) + "\n\n" + words(4)[0].prefix(5), "a drag")

    // A press whose release is lost ends by itself.
    let pressed = Date()
    if let down = host.monitorInput(event(.leftMouseDown, place("words-1", 4))) {
      window.sendEvent(down)
    }
    check(copied().isEmpty && Date().timeIntervalSince(pressed) < 5, "a press without a release")
    press(place("words-2", 4), to: place("words-4", 5))

    // The selection stays while its rows leave, and shows again when they are back.
    scroll(to: 6000)
    until("the rows to leave") { find("words-2") == nil && find("words-100") != nil }
    expect(
      copied(), String(page(2..<4).dropFirst(4)) + "\n\n" + words(4)[0].prefix(5), "rows away")
    check(!view("words-100").paintsSelection, "a row that is not selected")
    let far = visible()
    press(place("words-\(far)", 6), shift: true)
    expect(
      copied(),
      String(page(2..<far).dropFirst(4)) + "\n\n" + words(far)[0].prefix(6), "a Shift-click")
    check(view("words-\(far - 1)").paintsSelection, "a row between them")
    scroll(to: 0)
    until("the rows to return") { find("words-2") != nil && view("words-2").paintsSelection }
    check(!view("words-1").paintsSelection, "a row before the selection")

    // A drag below the list scrolls it, and takes each row that it goes past.
    let start = place("words-1", 4)
    let below = list.convert(
      NSPoint(x: 60, y: list.isFlipped ? list.bounds.maxY + 30 : -30), to: nil)
    var last = 0
    let drag = Timer(timeInterval: 0.02, repeats: true) { timer in
      MainActor.assumeIsolated {
        last = (0..<300).last { find("words-\($0)") != nil } ?? 0
        let done = last > 60
        NSApp.postEvent(event(done ? .leftMouseUp : .leftMouseDragged, below), atStart: false)
        if done { timer.invalidate() }
      }
    }
    RunLoop.main.add(drag, forMode: .eventTracking)
    if let down = host.monitorInput(event(.leftMouseDown, start)) { window.sendEvent(down) }
    check(find("words-1") == nil, "the first row stayed")
    let dragged = copied()
    let rows = dragged.components(separatedBy: "Row ").count
    check(rows > 40, "a drag through \(rows) rows")
    expect(
      dragged, String(page(1..<300).dropFirst(4).prefix(dragged.count)), "a drag that scrolls")

    // Select All covers the rows that were never mounted.
    let began = Date()
    window.firstResponder!.tryToPerform(#selector(NSResponder.selectAll(_:)), with: nil)
    let took = Date().timeIntervalSince(began)
    expect(copied(), page(0..<300), "Select All")
    FileHandle.standardError.write(Data("Select All took \(took * 1000) ms\n".utf8))

    // AppKit does no idle work in a hidden window, so this reads the setting.
    check(
      host.editorData.pageReader!.layoutManager?.backgroundLayoutEnabled == false,
      "words that nothing shows are laid out")

    // A row after the others keeps the selection. Other words in one of them end it.
    check(host.performAccessiblePress(find("add")!), "the press")
    until("another row") { rowCount(host, owner) == 301 }
    expect(copied(), page(0..<300), "a row after the others")
    check(find("words-200") == nil, "the changed row is mounted")
    check(host.performAccessiblePress(find("change")!), "the press")
    until("the other words") {
      rowWords(host, owner, 200..<201)?.first?.first?.hasPrefix("Changed") == true
    }
    scroll(to: 3000)
    until("the end of the selection") { copied().isEmpty }
    check(
      (0..<301).allSatisfy { find("words-\($0)") == nil || !view("words-\($0)").paintsSelection },
      "a selection of changed rows")
  }
}
