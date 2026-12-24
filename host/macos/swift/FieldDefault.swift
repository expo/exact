@MainActor func pressFieldDefault(
  _ host: SessionView, _ id: UInt32, _ editor: NSTextView, _ window: NSWindow,
  owns: @escaping (NSButton) -> Bool
) -> Bool {
  guard let field = host.snapshot?.node(id), field.flags & SceneFlag.fieldSubmit == 0 else {
    return false
  }
  guard host.commitActiveFieldDraft(for: id) else { return true }
  // A pending edit can replace the button or change whether it is enabled.
  let draft = editor.string
  func pressWhenReady() {
    guard !host.retired, window.firstResponder === editor,
      host.snapshot?.node(id)?.generation == field.generation,
      !editor.hasMarkedText(), macSameUTF8(editor.string, draft)
    else { return }
    if !macEditsSettled(host, includingModules: false) {
      guard host.sessionError().isEmpty else { return }
      DispatchQueue.main.asyncAfter(deadline: .now() + .milliseconds(2)) { pressWhenReady() }
    } else if let button = window.defaultButtonCell?.controlView as? NSButton,
      button.isEnabled, owns(button)
    {
      button.performClick(nil)
    }
  }
  pressWhenReady()
  return true
}
