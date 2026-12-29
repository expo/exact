extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView, macCoreOffMain == expectsWorker else { fatalError() }
    func find(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func log() -> String { find("log").flatMap { host.snapshot?.text($0) } ?? "" }
    func until(_ label: String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(8)
      while !ready() {
        if Date() > deadline { fatalError("\(label): \(log())") }
        RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
    }
    until("search") { find("toolbar") != nil && find("inline") != nil }
    if !window.isKeyWindow { window.becomeKey() }
    var expected = ""
    for name in ["toolbar", "inline"] {
      let id = find(name)!
      guard host.focusMacNodeById(id, notifyEngine: true),
        let field = (host.views[id] ?? appSearchField(host, id)) as? NSSearchField,
        let editor = field.currentEditor() as? NSTextView
      else { fatalError("focus \(name)") }
      func buttons() -> [NSButton] {
        field.subviews.compactMap { ($0 as? NSScrollView)?.documentView?.subviews as? [NSButton] }
          .first ?? []
      }
      func expect(_ event: String, _ count: Int) {
        expected += event + ";"
        until("\(name) \(expected) \(buttons().count)") {
          log() == expected && buttons().count == count
        }
        precondition(field.currentEditor() === editor && window.firstResponder === editor)
      }
      precondition(buttons().map(\.title) == ["Study ×", "Study ×", "Tag ×"])
      editor.setSelectedRange(NSRange(location: 0, length: 0))
      editor.doCommand(by: #selector(NSResponder.deleteBackward(_:)))
      expect("deck-1,deck-2", 2)
      editor.undoManager!.undo()
      expect("deck-1,deck-2,tag", 3)
      precondition(editor.string == "海辺")
      if name == "toolbar" {
        buttons()[0].performClick(nil)
        expect("deck-2,tag", 2)
        editor.undoManager!.undo()
        expect("deck-1,deck-2,tag", 3)
        continue
      }
      editor.setMarkedText(
        "かな", selectedRange: NSRange(location: 2, length: 0),
        replacementRange: NSRange(location: 2, length: 0))
      let mark = editor.markedRange()
      precondition(mark.length == 2)
      expect("海辺かな", 3)
      buttons()[2].performClick(nil)
      expect("deck-1,deck-2", 2)
      field.layoutSubtreeIfNeeded()
      precondition(editor.markedRange() == mark)
      editor.insertText("仮名", replacementRange: mark)
      expect("海辺仮名", 2)
      precondition(editor.string == "海辺仮名")
    }
    window.orderOut(nil)
  }
}
