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
    window.layoutIfNeeded()
    func reader(_ name: String) -> MacParagraph {
      MacParagraph.reader(host.views[find(name)!] as! SceneTextView)!
    }
    func transfer(to view: MacParagraph) {
      precondition(window.makeFirstResponder(view))
      var settled = false
      DispatchQueue.main.async { settled = true }
      until { settled }
    }
    let first = reader("first")
    let last = reader("last")
    let board = NSPasteboard.withUniqueName()
    defer { board.releaseGlobally() }
    func check(_ expected: String) {
      let sender = window.firstResponder as! MacParagraph
      board.declareTypes(sender.writablePasteboardTypes, owner: nil)
      precondition(sender.writeSelection(to: board, types: sender.writablePasteboardTypes))
      let copied = board.string(forType: .string)
      precondition(copied == expected, "copied \(copied ?? "nothing"), expected \(expected)")
    }
    func event(
      _ type: NSEvent.EventType, _ view: MacParagraph, _ offset: Int,
      shift: Bool = false, count: Int = 1
    ) -> NSEvent {
      let rect = view.firstRect(
        forCharacterRange: NSRange(location: offset, length: 0), actualRange: nil)
      let inset = offset == view.string.utf16.count ? -0.5 : 0.25
      let point = window.convertPoint(fromScreen: NSPoint(x: rect.minX + inset, y: rect.midY))
      precondition(host.contentHit(at: point, in: window.contentView) === view)
      return NSEvent.mouseEvent(
        with: type, location: point, modifierFlags: shift ? .shift : [],
        timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
        context: nil, eventNumber: 1, clickCount: count, pressure: 1)!
    }
    first.mouseDown(with: event(.leftMouseDown, first, 4))
    first.mouseDragged(with: event(.leftMouseDragged, last, 10))
    first.mouseUp(with: event(.leftMouseUp, last, 10))
    let span = "first paragraph.\n\nThe second"
    check(span)
    precondition(first.selectedRange() == NSRange(location: 4, length: 16))
    precondition(last.selectedRange() == NSRange(location: 0, length: 10))
    func menuCopy(_ view: MacParagraph, _ offset: Int, _ expected: String) {
      let menu = view.menu(for: event(.rightMouseDown, view, offset))!
      let copy = menu.items.first { $0.action == #selector(NSText.copy(_:)) }!
      precondition(view.validateMenuItem(copy) && first.validateMenuItem(copy))
      precondition(host.editorData.selectionGroup != nil)
      board.clearContents()
      precondition(NSApp.sendAction(copy.action!, to: view, from: board))
      precondition(board.string(forType: .string) == expected)
      check(expected)
    }
    menuCopy(last, 5, span)
    // A window transfers focus before it delivers the Shift-click.
    transfer(to: last)
    last.mouseDown(with: event(.leftMouseDown, last, 3, shift: true))
    check("first paragraph.\n\nThe")
    last.mouseDown(with: event(.leftMouseDown, last, 10))
    last.mouseDragged(with: event(.leftMouseDragged, first, 4))
    last.mouseUp(with: event(.leftMouseUp, first, 4))
    check(span)
    first.mouseDown(with: event(.leftMouseDown, first, first.string.utf16.count))
    first.mouseDragged(with: event(.leftMouseDragged, last, 3))
    first.mouseUp(with: event(.leftMouseUp, last, 3))
    menuCopy(first, first.string.utf16.count, "\n\nThe")
    transfer(to: reader("own"))
    precondition(host.editorData.selectionGroup == nil && last.selectedRange().length == 0)
    last.selectAll(nil)
    check("The first paragraph.\n\nThe second paragraph.")
    last.setSelectedRange(NSRange(location: 0, length: 3))
    check("The")
    precondition(first.selectedRange().length == 0)
    for count in [2, 3] {
      last.selectAll(nil)
      NSApp.postEvent(event(.leftMouseUp, first, 5, count: count), atStart: true)
      first.mouseDown(with: event(.leftMouseDown, first, 5, count: count))
      check(count == 2 ? "first" : first.string)
      precondition(last.selectedRange().length == 0)
    }
    for (name, expected) in [("nested", "Nested\n\ngroup"), ("own", "Independent")] {
      let view = reader(name)
      precondition(window.makeFirstResponder(view))
      view.selectAll(nil)
      check(expected)
    }
    let runs = reader("runs")
    runs.selectAll(nil)
    check("OneTwo\n\nRead\n\nActions")
    let markdown = reader("markdown")
    let link = markdown.textStorage?.attribute(.link, at: 0, effectiveRange: nil) as? URL
    precondition(link?.absoluteString == "https://example.org")
    let clicks = GroupLinkClicks()
    markdown.delegate = clicks
    NSApp.postEvent(event(.leftMouseUp, markdown, 1), atStart: true)
    markdown.mouseDown(with: event(.leftMouseDown, markdown, 1))
    precondition(clicks.destination == link)
    markdown.delegate = nil
    let actions = reader("actions")
    precondition(actions.menu(for: event(.rightMouseDown, actions, 2)) == nil)
    until { find("opened") != nil }
    precondition(window.makeFirstResponder(first))
    first.selectAll(nil)
    precondition(host.performAccessiblePress(find("replace")!))
    until { last.string == "Updated" }
    precondition(first.selectedRange().length == 0 && last.selectedRange().length == 0)
    first.selectAll(nil)
    check("The first paragraph.\n\nUpdated")
    precondition(host.performAccessiblePress(find("hide")!))
    until { find("last") == nil }
    precondition(host.editorData.selectionGroup == nil && first.selectedRange().length == 0)
    first.selectAll(nil)
    check(first.string)

    let view = first.superview as! SceneTextView
    MacParagraph.configure(host, view, host.snapshot!, find("own")!, true, false)
    let standalone = MacParagraph.reader(view)!
    precondition(type(of: standalone) == MacParagraph.self && standalone !== first)
  }
}

private final class GroupLinkClicks: NSObject, NSTextViewDelegate {
  var destination: URL?

  func textView(_ textView: NSTextView, clickedOnLink link: Any, at index: Int) -> Bool {
    destination = link as? URL
    return true
  }
}
