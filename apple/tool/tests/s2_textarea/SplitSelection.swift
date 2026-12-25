import UIKit

extension TextAreaProbeMain {
  // One drag over text of both directions can select two ranges.
  @available(iOS 26.0, *)
  static func checkSplitFormatting(_ host: SessionView, _ editor: MarkdownTextArea) {
    let source = "one two three"
    let formatted = "**one** two **three**"
    let split = [NSRange(0..<3), NSRange(8..<13)]
    let after = [NSRange(2..<5), NSRange(14..<19)]
    func bold() -> UIAction? {
      let menu = host.textView(
        editor, editMenuForTextInRanges: editor.selectedRanges.map { NSValue(range: $0) },
        suggestedActions: [])
      let formats = (menu?.children.last as? UIMenu)?.children ?? []
      check(!formats.contains { $0.title == "Toggle Link" }, "a split selection offered a link")
      return formats.first { $0.title == "Bold" } as? UIAction
    }
    editor.text = source
    editor.undoManager?.removeAllActions()
    editor.selectedRanges = split
    guard let command = bold() else {
      check(false, "a split selection lost Bold")
      return
    }
    check(command.state == .off, "unformatted ranges marked bold")
    editor.selectedRange = NSRange(0..<13)
    UIControl().sendAction(command)
    check(editor.text == source, "stale split command formatted the enclosing range")

    editor.selectedRanges = split
    let posts = host.posts.count
    UIControl().sendAction(command)
    check(editor.text == formatted, "split Bold produced \(editor.text.debugDescription)")
    check(editor.selectedRanges == after, "split Bold selected \(editor.selectedRanges)")
    check(
      host.posts.count == posts + 1 && host.posts.last?.1 == formatted,
      "split Bold must deliver one complete edit")
    check(bold()?.state == .on, "split Bold lost its active state")
    for _ in 0..<2 {
      editor.undoManager?.undo()
      check(editor.text == source, "one Undo left \(editor.text.debugDescription)")
      check(editor.selectedRanges == split, "Undo selected \(editor.selectedRanges)")
      check(editor.undoManager?.canUndo == false, "split Bold took more than one undo step")
      editor.undoManager?.redo()
      check(editor.text == formatted, "Redo produced \(editor.text.debugDescription)")
      check(editor.selectedRanges == after, "Redo selected \(editor.selectedRanges)")
    }
    editor.undoManager?.removeAllActions()
  }
}
