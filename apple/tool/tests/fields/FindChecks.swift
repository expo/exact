import UIKit

// XCTest can type committed text but cannot begin a composition.
@MainActor final class FindChecks: NSObject {
  init(_: SessionView) {
    super.init()
    NotificationCenter.default.addObserver(
      self, selector: #selector(editing), name: UITextField.textDidBeginEditingNotification,
      object: nil)
  }

  @objc private func editing(_ note: Notification) {
    guard let field = note.object as? UITextField else { return }
    if field.textInputHost == nil {
      field.selectAll(nil)
      field.insertText("needle")
    } else {
      field.addTarget(self, action: #selector(validate), for: .editingChanged)
      validate(field)
    }
    field.setMarkedText("かな", selectedRange: NSRange(2..<2))
  }

  @objc private func validate(_ field: UITextField) {
    guard let screen = field.window?.rootViewController as? ScreenController else { return }
    let enabled = screen.canPerformAction(#selector(UIResponder.find(_:)), withSender: nil)
    field.accessibilityIdentifier = enabled ? "Find enabled" : "Find disabled"
  }
}
