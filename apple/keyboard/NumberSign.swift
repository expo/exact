import UIKit

extension SessionView {
  func numberSign(_ id: UInt32) -> Selector? {
    guard let row: ExactSceneFieldHints = snapshot?.row(id, .fieldhints),
      row.editor_events & 64 != 0
    else { return nil }
    return #selector(UITextField.insertMinus)
  }
}

extension UITextField {
  @objc fileprivate func insertMinus() {
    guard isFirstResponder, isEnabled, markedTextRange == nil,
      textInputHost?.numberSign(UInt32(clamping: tag)) != nil
    else { return }
    insertText("-")
  }
}
