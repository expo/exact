extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fatalError("missing window") }
    func find(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func until(_ label: String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(8)
      while !ready() {
        if Date() > deadline { fatalError("waiting for \(label)") }
        RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
    }
    until("the hint") { find("hint") != nil }
    if !window.isKeyWindow { window.becomeKey() }
    guard let id = find("deck"), let field = host.views[id] as? NSTextField,
      window.makeFirstResponder(field), let editor = field.currentEditor() as? NSTextView
    else { fatalError("missing deck editor") }
    let original = field.frame
    let current = NSRange(location: NSNotFound, length: 0)
    for word in ["に", "にほん", ""] {
      editor.setMarkedText(
        word, selectedRange: NSRange(location: word.utf16.count, length: 0),
        replacementRange: current)
      until("the footer for \(word)") {
        host.snapshot?.text(id) == word && (find("hint") != nil) == word.isEmpty
      }
      guard editor.hasMarkedText() == !word.isEmpty, editor.string == word,
        field.currentEditor() === editor, field.frame == original
      else { fatalError("the footer disturbed the editor") }
    }
  }
}
