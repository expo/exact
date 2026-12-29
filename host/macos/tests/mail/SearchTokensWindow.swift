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
      func buttons() -> [NSButtonCell] {
        field.cell?.accessibilityChildren()?.compactMap { $0 as? NSButtonCell } ?? []
      }
      func expect(_ event: String, _ count: Int) {
        expected += event + ";"
        until("\(name) \(expected) \(buttons().count)") {
          log() == expected && buttons().count == count
        }
        precondition(field.currentEditor() === editor && window.firstResponder === editor)
      }
      let toolbar = name == "toolbar"
      let labels =
        toolbar ? ["Remove Study", "Remove Study", "Remove Tag"] : ["Remove Study", "Remove Tag"]
      let decks = toolbar ? "deck-1,deck-2" : "deck-2"
      let query = toolbar ? "海辺" : "海辺仮名"
      precondition(buttons().map { $0.accessibilityLabel() } == labels)
      editor.setSelectedRange(NSRange(location: 0, length: 0))
      editor.doCommand(by: #selector(NSResponder.deleteBackward(_:)))
      expect(decks, labels.count - 1)
      editor.undoManager!.undo()
      expect(decks + ",tag", labels.count)
      precondition(editor.string == query)
      editor.setMarkedText(
        "かな", selectedRange: NSRange(location: 2, length: 0),
        replacementRange: NSRange(location: 2, length: query.utf16.count - 2))
      let mark = editor.markedRange()
      precondition(mark.length == 2)
      expect("海辺かな", labels.count)
      _ = buttons()[toolbar ? 0 : 1].accessibilityPerformPress()
      expect(toolbar ? "deck-2,tag" : "deck-2", labels.count - 1)
      field.layoutSubtreeIfNeeded()
      precondition(editor.markedRange() == mark)
      editor.insertText("仮名", replacementRange: mark)
      expect("海辺仮名", labels.count - 1)
      precondition(editor.string == "海辺仮名")
    }
    window.orderOut(nil)
  }
}
