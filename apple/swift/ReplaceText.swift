import UIKit

extension SessionView {
  // A plan with a Markdown editor and `format` links the concrete overload.
  @inline(__always) private func formatMarkdown<T>(_: T, owner: UInt32?) -> Bool { false }

  func replaceTextCommand(_ words: ArraySlice<(UInt32, UInt32)>) -> Bool {
    var pending: TextReplacement?
    var focused = false
    for (kind, argument) in words {
      TextReplacement.consume(&pending, kind, argument) { edit in
        if edit.formats {
          focused = formatMarkdown(edit, owner: nil) || focused
          return
        }
        guard let field = views[edit.node] as? any TextInputView,
          field.markedTextRange == nil, textInputPermitsEdit(field),
          let window,
          (KeyboardHost.firstResponder(in: window) as? UITextInput)?.markedTextRange == nil,
          focusEditor(edit.node), field.isFirstResponder, views[edit.node] === field,
          field.markedTextRange == nil, textInputPermitsEdit(field)
        else { return }
        focused = true
        guard let node = snapshot?.node(edit.node) else { return }
        edit.normalized(singleLine: node.flags & SceneFlag.fieldMultiline == 0).apply(to: field)
      }
    }
    return focused
  }
}

extension TextReplacement {
  @MainActor func apply(to field: any TextInputView) {
    guard let selection = field.textInputSelection else { return }
    guard let edit = ranges(in: field.textInputText, selected: selection),
      let target = field.textInputRange(edit.target)
    else { return }
    if let single = field as? UITextField {
      let source = field.textInputText as NSString
      single.text = source.replacingCharacters(in: edit.target, with: text)
      single.textInputHost?.edit(single)
    } else {
      field.replace(target, withText: text)
    }
    if let next = field.textInputRange(edit.selection) { field.selectedTextRange = next }
  }
}
