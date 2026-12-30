extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    NSApp.finishLaunching()
    startIfNeeded()
    guard let window, let host = sessionView, macCoreOffMain == expectsWorker else {
      fatalError("missing window or wrong owner")
    }
    func id(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func text(_ name: String) -> String { id(name).flatMap { host.snapshot?.text($0) } ?? "" }
    func field(_ n: Int) -> SceneTextField? {
      id("word-\(n)").flatMap { host.views[$0] } as? SceneTextField
    }
    /// AppKit activates the app and its window through events.
    func turn() {
      if let event = NSApp.nextEvent(
        matching: .any, until: Date().addingTimeInterval(0.05), inMode: .default, dequeue: true)
      {
        NSApp.sendEvent(event)
      }
    }
    func until(_ step: String, _ ready: () -> Bool) {
      let limit = Date().addingTimeInterval(8)
      while !ready() || !macEditsSettled(host) {
        if Date() > limit {
          fatalError(
            "\(step): \(text("state")), typed \(text("typed")), \(String(describing: window.firstResponder))"
          )
        }
        turn()
      }
    }
    func need(_ step: String, _ holds: Bool) {
      if !holds {
        fatalError("\(step): \(text("state")), \(String(describing: window.firstResponder))")
      }
    }
    /// Runs the action of a button as a change from elsewhere. A click confirms the conversion.
    func run(_ name: String) {
      let scene = host.snapshot!
      let button = scene.node(id(name)!)!
      let target = ExactSceneTarget(
        revision: scene.header.revision, node: button.node, generation: button.generation)
      need(name, postAppPress(host.session!, target, scene))
      host.take()
    }
    until("mount") { field(0) != nil }
    func isActive() -> Bool { NSApp.isActive && window.isKeyWindow }
    let limit = Date().addingTimeInterval(8)
    while !isActive() && Date() < limit { turn() }
    var active = isActive()
    // Behind a locked screen, run every step before the refusal below.
    if !active { window.becomeKey() }
    let list = id("words")!
    let scroll = host.views[list] as! SceneScrollView
    func onScreen(_ n: Int) -> Bool {
      field(n).map { $0.visibleRect.intersects($0.bounds) } == true
    }
    /// Scrolls until row `n` is on screen.
    func show(_ n: Int, at y: Int) {
      need(
        "scroll to \(y)",
        scriptAppScroll(host, list, Double(y)) && scriptAppScrollSettle(host, list))
      host.flushMacScrollReports()
      until("row \(n)") {
        onScreen(n) && abs(scroll.contentView.bounds.minY - CGFloat(y)) < 1
      }
    }
    var ends = 0
    /// Focuses row 100 and leaves an unfinished conversion with the caret between its characters.
    func compose() -> (SceneTextField, NSTextView) {
      let edited = field(100)!
      need("focus", window.makeFirstResponder(edited))
      let editor = edited.currentEditor() as! NSTextView
      editor.setMarkedText(
        "かな", selectedRange: NSRange(location: 1, length: 0),
        replacementRange: NSRange(location: NSNotFound, length: 0))
      until("composition") { text("state").contains(" 100 ") }
      return (edited, editor)
    }
    func check(_ step: String, _ edited: SceneTextField, _ editor: NSTextView) {
      active = active && isActive()
      guard field(100) === edited, edited.window === window, edited.currentEditor() === editor,
        window.firstResponder === editor, editor.string == "かな",
        editor.markedRange() == NSRange(location: 0, length: 2),
        editor.selectedRange() == NSRange(location: 1, length: 0), ends == 0
      else {
        fatalError(
          "\(step): same field \(field(100) === edited), \(editor.string) marked \(editor.markedRange()), caret \(editor.selectedRange()), \(ends) ends, \(String(describing: window.firstResponder))"
        )
      }
    }

    show(100, at: 4800)
    var (edited, editor) = compose()
    let observer = NotificationCenter.default.addObserver(
      forName: NSControl.textDidEndEditingNotification, object: nil, queue: nil
    ) { _ in MainActor.assumeIsolated { ends += 1 } }
    defer { NotificationCenter.default.removeObserver(observer) }
    check("start", edited, editor)
    show(20, at: 960)
    need("only row 100", !onScreen(100) && field(99) == nil && field(101) == nil)
    check("away", edited, editor)
    run("insert")
    until("insertion") { text("state").hasPrefix("201 ") }
    check("insertion", edited, editor)
    show(180, at: 8688)
    check("below", edited, editor)
    show(100, at: 4848)
    check("return", edited, editor)
    need("one visit", text("state") == "201 100 +100")

    // The end of the edit releases the row, and the confirmed text reaches the app.
    show(20, at: 1008)
    need("leave", window.makeFirstResponder(nil))
    until("blur") { text("state") == "201 -1 +100-" && field(100) == nil }
    need("confirmed text", ends == 1 && text("typed") == "かな")

    // Deleting the edited row ends its edit and leaves the next row alone.
    show(100, at: 4848)
    ends = 0
    (edited, editor) = compose()
    check("second edit", edited, editor)
    let next = field(101)!
    run("delete")
    until("deletion") { text("state").hasPrefix("200 ") && field(100) == nil }
    need("removed row", edited.window == nil && field(101) === next)
    let fields = host.views.values.compactMap { $0 as? SceneTextField }
    guard ends == 1, !fields.isEmpty,
      fields.allSatisfy({ $0.currentEditor() == nil && $0.stringValue.isEmpty })
    else {
      fatalError("deletion: \(ends) ends, \(String(describing: window.firstResponder))")
    }
    // The next row starts an edit of its own.
    need("next focus", window.makeFirstResponder(next))
    until("next row") { text("state").contains(" 101 ") }
    need("empty next row", next.currentEditor()?.string == "")
    guard active else {
      fatalError("Every step held, but the window was not active. Unlock the screen and run again.")
    }
  }
}
