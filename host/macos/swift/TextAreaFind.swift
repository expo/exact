extension SceneTextAreaView {
  func configureFind(_ snapshot: Snapshot, enabled: Bool) {
    let hints: ExactSceneFieldHints? = snapshot.row(nodeId, .fieldhints)
    let find = enabled && (hints?.editor_events ?? 0) & 128 != 0
    guard usesFindBar != find else { return }
    if !find { enclosingScrollView?.isFindBarVisible = false }
    usesFindBar = find
    isIncrementalSearchingEnabled = find
  }
}

@MainActor func macEditorFind(_ host: SessionView, _ event: NSEvent) -> Bool {
  let modifiers = event.modifierFlags.intersection([.command, .shift, .control, .option])
  let action: NSTextFinder.Action
  switch (event.charactersIgnoringModifiers, modifiers) {
  case ("f", .command): action = .showFindInterface
  case ("g", .command): action = .nextMatch
  case ("G", [.command, .shift]), ("g", [.command, .shift]): action = .previousMatch
  case ("\u{1B}", []): action = .hideFindInterface
  default: return false
  }
  guard let window = event.window ?? host.window,
    let focus = window.firstResponder as? NSView,
    let scroll = focus.ancestorArea, let area = scroll.documentView as? SceneTextAreaView,
    area.host === host, area.usesFindBar,
    focus === area || scroll.findBarView.map({ focus.isDescendant(of: $0) }) == true
  else { return false }
  if action == .hideFindInterface && !scroll.isFindBarVisible { return false }
  if (focus as? NSTextView)?.hasMarkedText() == true { return action != .hideFindInterface }
  let item = NSMenuItem()
  item.tag = action.rawValue
  area.performTextFinderAction(item)
  if action == .hideFindInterface { window.makeFirstResponder(area) }
  return true
}

extension NSView {
  fileprivate var ancestorArea: SceneTextAreaScroll? {
    var view: NSView? = self
    while let current = view {
      if let area = current as? SceneTextAreaScroll { return area }
      view = current.superview
    }
    return nil
  }
}
