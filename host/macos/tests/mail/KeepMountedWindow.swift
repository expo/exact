extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    if !ExactWindow.headless { NSApp.finishLaunching() }
    startIfNeeded()
    guard let window, let host = sessionView, macCoreOffMain == expectsWorker else {
      fatalError("missing window or wrong owner")
    }
    func id(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func text(_ name: String) -> String { id(name).flatMap { host.snapshot?.text($0) } ?? "" }
    func field(_ n: Int) -> SceneTextField? {
      id("word-\(n)").flatMap { host.views[$0] } as? SceneTextField
    }
    func windowReady() -> Bool { ExactWindow.headless || (NSApp.isActive && window.isKeyWindow) }
    func until(_ step: String, _ ready: () -> Bool) {
      let limit = Date().addingTimeInterval(8)
      while !ready() || !macEditsSettled(host) {
        if Date() > limit {
          if !windowReady() { fatalError("\(step) needs an active window. Unlock the screen.") }
          fatalError(
            "\(step): \(text("state")), confirmed \(text("confirmed")), \(String(describing: window.firstResponder))"
          )
        }
        let deadline = Date().addingTimeInterval(0.05)
        if ExactWindow.headless {
          RunLoop.main.run(mode: .default, before: deadline)
        } else if let event = NSApp.nextEvent(
          matching: .any, until: deadline, inMode: .default, dequeue: true)
        {
          NSApp.sendEvent(event)
        }
      }
      need("window lost activation during \(step)", windowReady())
    }
    func need(_ step: String, _ holds: Bool) {
      if !holds {
        fatalError("\(step): \(text("state")), \(String(describing: window.firstResponder))")
      }
    }
    // Publish a change from the app. Pressing the button would first confirm the conversion.
    func updateRows(_ name: String) {
      let scene = host.snapshot!
      let button = scene.node(id(name)!)!
      let target = ExactSceneTarget(
        revision: scene.header.revision, node: button.node, generation: button.generation)
      need(name, host.finishActivation(postAppPress(host.session!, target, scene)))
    }
    until("mount") { field(0) != nil && windowReady() }
    if ExactWindow.headless { window.becomeKey() }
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
    let center = NotificationCenter.default
    func observeEnds(of field: SceneTextField) -> NSObjectProtocol {
      center.addObserver(
        forName: NSControl.textDidEndEditingNotification, object: field, queue: nil
      ) { _ in MainActor.assumeIsolated { ends += 1 } }
    }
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
    let blur = observeEnds(of: edited)
    check("start", edited, editor)
    show(20, at: 960)
    need("only row 100", !onScreen(100) && field(99) == nil && field(101) == nil)
    check("away", edited, editor)
    updateRows("insert")
    until("insertion") { text("state").hasPrefix("201 ") }
    check("insertion", edited, editor)
    show(180, at: 8688)
    check("below", edited, editor)
    show(100, at: 4848)
    check("return", edited, editor)
    need("one visit", text("state") == "201 100 +100")

    show(20, at: 1008)
    check("before blur", edited, editor)
    need("text confirmed before blur", text("confirmed").isEmpty)
    need("leave", window.makeFirstResponder(nil))
    until("blur") { text("state") == "201 -1 +100-" && field(100) == nil }
    need("confirmed text", ends == 1 && text("confirmed") == "かな")
    center.removeObserver(blur)

    // Deleting the edited row ends its edit and leaves the next row alone.
    show(100, at: 4848)
    ends = 0
    (edited, editor) = compose()
    let deletion = observeEnds(of: edited)
    defer { center.removeObserver(deletion) }
    check("second edit", edited, editor)
    let next = field(101)!
    updateRows("delete")
    until("deletion") { text("state").hasPrefix("200 ") && field(100) == nil }
    need("deleted key", text("state") == "200 -1 +100-+100" && host.fieldFocus == nil)
    need("removed row", edited.window == nil && field(101) === next)
    need("deleted editor still first responder", window.firstResponder !== editor)
    let fields = host.views.values.compactMap { $0 as? SceneTextField }
    guard ends == 1, !fields.isEmpty,
      fields.allSatisfy({ $0.currentEditor() == nil && $0.stringValue.isEmpty })
    else {
      fatalError("deletion: \(ends) ends, \(String(describing: window.firstResponder))")
    }
    // The next row starts an edit of its own.
    need("next focus", window.makeFirstResponder(next))
    until("next row") { text("state").contains(" 101 ") }
    need("new edit", text("state") == "200 101 +100-+100+101" && ends == 1)
    need("empty next row", next.currentEditor()?.string == "")
  }
}
