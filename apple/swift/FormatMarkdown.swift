import UIKit

extension SessionView {
  func formatMarkdown(_ edit: TextReplacement) -> Bool {
    formatMarkdown(edit, owner: snapshot?.node(edit.node)?.generation)
  }

  var composesText: Bool {
    let input = window.flatMap { KeyboardHost.firstResponder(in: $0) as? UITextInput }
    return input?.markedTextRange != nil
  }

  /// Nil if the command changed the field. A command that cannot leaves the focus where it is.
  func format(_ edit: TextReplacement) -> FormatRefusal? {
    guard let area = views[edit.node] as? MarkdownTextArea, area.markdownMode != 0
    else { return .noField }
    let (command, argument) = edit.words
    let run: () -> Bool
    if argument.isEmpty, let move = area.moveBlock(command) {
      // A block moves only in the editor that already has the focus.
      guard area.isFirstResponder else { return .noChange }
      run = move
    } else {
      guard area.change(command, argument) != nil else { return .noChange }
      run = { area.applyMarkdown(command, argument) }
    }
    guard focusEditor(edit.node), area.isFirstResponder, views[edit.node] === area,
      area.markdownMode != 0
    else { return .noFocus }
    return run() ? nil : .noChange
  }
}
