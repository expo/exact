extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    let host = sessionView!
    let window = window!
    func find(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func until(_ condition: () -> Bool) {
      let deadline = Date().addingTimeInterval(10)
      while !condition() {
        precondition(Date() < deadline, "waiting for the selection fixture")
        _ = RunLoop.main.run(mode: .default, before: Date(timeIntervalSinceNow: 0.05))
      }
    }
    until { find("last") != nil }
    window.alphaValue = 0
    window.makeKeyAndOrderFront(nil)
    window.becomeKey()
    window.layoutIfNeeded()
    func check(_ ok: Bool, _ what: @autoclosure () -> String, line: Int = #line) {
      if !ok { fatalError("line \(line): \(what())") }
    }
    func view(_ name: String) -> SceneTextView { host.views[find(name)!] as! SceneTextView }
    let (first, last) = (view("first"), view("last"))
    var page: MacPageReader { host.editorData.pageReader! }
    let board = NSPasteboard.withUniqueName()
    // Redirect the system clipboard only for this window exercise.
    let general = class_getClassMethod(NSPasteboard.self, #selector(getter: NSPasteboard.general))!
    let isolated: @convention(block) (AnyObject) -> NSPasteboard = { _ in board }
    let original = method_setImplementation(general, imp_implementationWithBlock(isolated))
    defer {
      imp_removeBlock(method_setImplementation(general, original))
      board.releaseGlobally()
    }
    check(NSPasteboard.general.name == board.name, "the clipboard")
    func expect(_ expected: String, line: Int = #line) {
      board.clearContents()
      window.firstResponder?.tryToPerform(#selector(NSText.copy(_:)), with: nil)
      let copied = board.string(forType: .string)
      check(copied == expected, "copied \(copied ?? "nothing"), expected \(expected)", line: line)
    }
    func event(
      _ type: NSEvent.EventType, _ view: SceneTextView, _ offset: Int, shift: Bool = false,
      count: Int = 1, beyond: CGFloat? = nil
    ) -> NSEvent {
      let length = view.selectionWords.utf16.count
      let box = view.selectionBox(of: NSRange(location: min(offset, length - 1), length: 1))!
      let x = beyond.map { box.maxX + $0 } ?? (offset < length ? box.minX + 0.25 : box.maxX - 0.5)
      let point = view.convert(NSPoint(x: x, y: box.midY), to: nil)
      let hit = host.contentHit(at: point, in: window.contentView)
      check(hit?.isDescendant(of: view) == true, "\(offset) hits \(hit as Any)")
      return NSEvent.mouseEvent(
        with: type, location: point, modifierFlags: shift ? .shift : [],
        timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
        context: nil, eventNumber: 1, clickCount: count, pressure: 1)!
    }
    func click(_ view: SceneTextView, _ offset: Int, shift: Bool = false, count: Int = 1) {
      for click in 1...count {
        NSApp.postEvent(event(.leftMouseUp, view, offset, count: click), atStart: true)
        window.sendEvent(event(.leftMouseDown, view, offset, shift: shift, count: click))
      }
    }
    func drag(_ from: SceneTextView, _ start: Int, _ to: SceneTextView, _ end: Int) {
      NSApp.postEvent(event(.leftMouseUp, to, end), atStart: true)
      NSApp.postEvent(event(.leftMouseDragged, to, end), atStart: true)
      window.sendEvent(event(.leftMouseDown, from, start))
    }
    func menuCopy(_ view: SceneTextView, _ offset: Int, _ expected: String, line: Int = #line) {
      let target = MacParagraph.reader(view) ?? view
      let menu = target.menu(for: event(.rightMouseDown, view, offset))!
      let copy = menu.items.first { $0.action == #selector(NSText.copy(_:)) }!
      check(page.validateMenuItem(copy), "Copy is off", line: line)
      board.clearContents()
      check(NSApp.sendAction(copy.action!, to: window.firstResponder, from: copy), "Copy")
      let copied = board.string(forType: .string)
      check(copied == expected, "the menu copied \(copied ?? "nothing")", line: line)
      expect(expected, line: line)
    }
    let span = "first paragraph.\n\nThe second"
    drag(first, 4, last, 10)
    expect(span)
    check(first.painted.range == NSRange(location: 4, length: 16), "\(first.painted.range)")
    check(last.painted.range == NSRange(location: 0, length: 10), "\(last.painted.range)")
    menuCopy(last, 5, span)
    click(last, 3, shift: true)
    expect("first paragraph.\n\nThe")
    drag(last, 10, first, 4)
    expect(span)
    drag(last, 0, first, 10)
    menuCopy(first, 12, "paragraph.\n\n")
    drag(first, 20, last, 3)
    check(window.firstResponder === page && !first.paintsSelection, "the first paragraph")
    menuCopy(last, 1, "\n\nThe")
    click(view("own"), 2, count: 2)
    expect("Independent")
    check(!first.paintsSelection && !last.paintsSelection, "two selections")
    page.selectAll(from: last)
    expect("The first paragraph.\n\nThe second paragraph.")
    last.setAccessibilitySelectedTextRange(NSRange(location: 0, length: 3))
    expect("The")
    check(!first.paintsSelection, "a set selection keeps another")
    for count in [2, 3] {
      page.selectAll(from: last)
      click(first, 5, count: count)
      expect(count == 2 ? "first" : "The first paragraph.")
      check(!last.paintsSelection, "\(count) clicks keep another selection")
    }
    for (name, expected) in [("nested", "Nested\n\ngroup"), ("own", "Independent")] {
      page.selectAll(from: view(name))
      expect(expected)
    }

    // A paragraph that keeps a text view of its own is in the same selection.
    let (runs, linked, actions) = (view("runs"), view("markdown"), view("actions"))
    let markdown = MacParagraph.reader(linked)!
    check(MacParagraph.reader(runs) == nil && MacParagraph.reader(actions) != nil, "the readers")
    page.selectAll(from: runs)
    expect("OneTwo\n\nRead a paragraph\n\nActions")
    let token = NSPasteboard.PasteboardType("dev.exact.atom-source")
    check(
      !page.writablePasteboardTypes.contains(token) && board.data(forType: token) == nil,
      "padded text offered an atom source")
    drag(actions, 3, runs, 3)
    expect("Two\n\nRead a paragraph\n\nAct")
    check(markdown.selectedRange().length == markdown.string.utf16.count, "the link's paragraph")
    menuCopy(linked, 3, "Two\n\nRead a paragraph\n\nAct")
    page.selectAll(from: runs)
    markdown.setSelectedRange(NSRange(location: 0, length: 4))
    check(!runs.paintsSelection, "a reader's own selection keeps the page's")
    let link = markdown.textStorage?.attribute(.link, at: 0, effectiveRange: nil) as? URL
    check(link?.absoluteString == "https://example.org", "\(link as Any)")
    let clicks = GroupLinkClicks()
    markdown.delegate = clicks
    page.selectAll(from: runs)
    click(linked, 1)
    check(!runs.paintsSelection, "a link keeps the selection")
    check(clicks.destination == link, "the link")
    // Past the first line, TextKit reports the next character of the same link.
    let lines = linked.paintedLines
    let wrap = NSMaxRange(lines[0].range)
    let text = markdown.string as NSString
    let end = text.character(at: wrap - 1) == 32 ? wrap - 2 : wrap - 1
    clicks.destination = nil
    NSApp.postEvent(event(.leftMouseUp, runs, 0), atStart: true)
    NSApp.postEvent(event(.leftMouseDragged, runs, 0), atStart: true)
    window.sendEvent(event(.leftMouseDown, linked, end, beyond: 5))
    check(clicks.destination == nil, "the space beside a link opens it")
    board.clearContents()
    window.firstResponder?.tryToPerform(#selector(NSText.copy(_:)), with: nil)
    let beside = board.string(forType: .string) ?? ""
    check(beside.hasPrefix("OneTwo\n\nRead"), "copied \(beside)")
    markdown.delegate = nil
    check(
      MacParagraph.reader(actions)!.menu(for: event(.rightMouseDown, actions, 2)) == nil,
      "the system menu beside the app's")
    until { find("opened") != nil }

    page.selectAll(from: first)
    check(host.performAccessiblePress(find("replace")!), "the press")
    until { last.label?.text == "Updated" }
    check(!first.paintsSelection && !last.paintsSelection, "a selection of replaced words")
    page.selectAll(from: first)
    expect("The first paragraph.\n\nUpdated")
    check(host.performAccessiblePress(find("hide")!), "the press")
    until { find("last") == nil }
    check(!first.paintsSelection, "a selection of a paragraph that left")
    page.selectAll(from: first)
    expect("The first paragraph.")
  }
}

private final class GroupLinkClicks: NSObject, NSTextViewDelegate {
  var destination: URL?

  func textView(_ textView: NSTextView, clickedOnLink link: Any, at index: Int) -> Bool {
    destination = link as? URL
    return true
  }
}
