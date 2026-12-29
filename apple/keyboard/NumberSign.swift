import UIKit

extension SessionView {
  func numberSign(_ field: UITextField) -> Selector? {
    let id = UInt32(clamping: field.tag)
    guard let row: ExactSceneFieldHints = snapshot?.row(id, .fieldhints),
      row.editor_events & 64 != 0, textInputPermitsEdit(field)
    else { return nil }
    return #selector(UITextField.insertMinus)
  }
}

extension UITextField {
  @objc fileprivate func insertMinus() {
    guard isFirstResponder, isEnabled, markedTextRange == nil,
      let host = textInputHost, host.numberSign(self) != nil,
      let range = textInputSelection, host.acceptFieldLength(self, (range, "-"))
    else { return }
    insertText("-")
  }
}
