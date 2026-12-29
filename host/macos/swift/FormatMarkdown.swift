extension SessionView {
  var composesText: Bool { macWorkspaceComposing(self) }

  /// Nil if the command changed the field. A command that cannot leaves the focus where it is.
  func format(_ edit: TextReplacement) -> FormatRefusal? {
    let id = edit.node
    guard !retired, let field = views[id] as? SceneTextAreaScroll,
      macFieldNodeId(field) == id, let node = snapshot?.node(id),
      let area = Optional(field.textArea), area.isEditable, !area.hasMarkedText(),
      let editor = area.formatting as? MacMarkdownEditor, let storage = area.textStorage
    else { return .noField }
    let (command, argument) = edit.words
    let run: () -> Bool
    if argument.isEmpty, let move = editor.moveBlock(command) {
      // A block moves only in the editor that already has the focus.
      guard area.window?.firstResponder === area else { return .noChange }
      run = move
    } else {
      guard let change = markdownEdit(storage, macRanges(area), command, argument),
        fitsLength(area, change.text, change.span)
      else { return .noChange }
      run = { editor.edit(command, argument) }
    }
    guard focusMacNodeById(id, notifyEngine: true), !retired, views[id] === field,
      snapshot?.node(id)?.generation == node.generation, activeFocusedMacNodeId() == id,
      editor.editable === area
    else { return .noFocus }
    return run() ? nil : .noChange
  }
}
