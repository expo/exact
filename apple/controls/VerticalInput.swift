import UIKit

final class VerticalInput: VerticalInputBase {
  fileprivate func singleValue(_ value: String) -> String {
    value.replacingOccurrences(of: "\r", with: "").replacingOccurrences(of: "\n", with: "")
  }

  override var textInputText: String {
    get { super.textInputText }
    set { super.textInputText = singleValue(newValue) }
  }

  // A keyboard can send Return through UIKeyInput or the text view delegate.
  override func insertText(_ text: String) {
    guard text == "\n" || text == "\r" else {
      return super.insertText(singleValue(text))
    }
    textInputHost?.submitVerticalInput(self)
  }
}

@MainActor func replaceVerticalBreaks(_ area: SceneTextArea, _ range: NSRange, _ value: String)
  -> Bool
{
  guard let editor = area as? VerticalInput else { return false }
  // FieldPaste removes line breaks before UIKit asks about a pasted replacement.
  if value == "\n" || value == "\r" {
    editor.textInputHost?.submitVerticalInput(editor)
    return true
  }
  let clean = editor.singleValue(value)
  guard clean != value else { return false }
  if let place = editor.textInputRange(range) {
    editor.selectedTextRange = place
    if !clean.isEmpty {
      editor.insertText(clean)
    } else if !place.isEmpty {
      editor.deleteBackward()
    }
  }
  return true
}

@MainActor func verticalPaste(_ input: TextInputView) -> ((String) -> String)? {
  (input as? VerticalInput)?.singleValue
}
