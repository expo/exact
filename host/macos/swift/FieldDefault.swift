@MainActor func confirmFromField(_ host: SessionView?, _ id: UInt32, _ editor: NSTextView) -> Bool {
  guard let host, let field = host.snapshot?.node(id), field.flags & SceneFlag.fieldSubmit == 0,
    let window = editor.window, let button = window.defaultButtonCell?.controlView as? NSButton,
    let action = UInt32(exactly: button.tag), let target = host.snapshot?.node(action),
    let row: ExactSceneChromeItem = host.snapshot?.row(action, .chromeitem),
    row.flags & (1 << 12) != 0,
    window.toolbar?.items.contains(where: { $0.view === button }) == true
  else { return false }
  guard host.commitActiveFieldDraft(for: id) else { return true }
  // A pending edit can replace the button or change whether Save is enabled.
  let draft = editor.string
  func pressWhenReady() {
    guard !host.retired, macInputWindow(host) === window, window.firstResponder === editor,
      appOpenDialogsCount(host) == 0, !editor.hasMarkedText(), macSameUTF8(editor.string, draft),
      host.snapshot?.node(id)?.generation == field.generation,
      host.snapshot?.node(action)?.generation == target.generation
    else { return }
    if !macEditsSettled(host, includingModules: false) {
      guard host.sessionError().isEmpty else { return }
      DispatchQueue.main.asyncAfter(deadline: .now() + .milliseconds(2)) { pressWhenReady() }
    } else if let current = window.defaultButtonCell?.controlView as? NSButton,
      current.tag == Int(action), current.isEnabled
    {
      current.performClick(nil)
    }
  }
  pressWhenReady()
  return true
}
