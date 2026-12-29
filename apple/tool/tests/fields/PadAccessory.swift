import UIKit

enum SceneFlag { static let fieldSubmit: UInt32 = 1 }
@MainActor final class SessionView {
  func numberSign(_ field: UITextField) -> Selector? {
    field.tag == 1 ? #selector(UITextField.insertMinus) : nil
  }
  var snapshot: SessionView? { self }
  func node(_ id: UInt32) -> SessionView? { self }
  var flags = SceneFlag.fieldSubmit
}

extension UITextField {
  @objc func insertMinus() {}
  @objc func submitFromAccessory() {}
}

private final class PadField: UITextField {
  var idiom = UIUserInterfaceIdiom.phone
  override var traitCollection: UITraitCollection { UITraitCollection(userInterfaceIdiom: idiom) }
  override var isFirstResponder: Bool { true }
}

@main struct PadAccessory {
  @MainActor static func main() {
    let host = SessionView()
    let field = PadField()
    let shortcuts = field.inputAssistantItem.trailingBarButtonGroups
    let next = CommandLine.arguments.last!
    let done = UIBarButtonItem(barButtonSystemItem: .done, target: nil, action: nil)
    for pad: UIKeyboardType in [.numberPad, .decimalPad, .phonePad] {
      field.keyboardType = pad
      field.textContentType = nil
      field.returnKeyType = .next
      guard host.updateFieldAccessory(field, refreshing: false),
        let toolbar = field.inputAccessoryView as? UIToolbar,
        let button = toolbar.items?.last, button.title == next, button.accessibilityLabel == next,
        button.target === field, button.action == #selector(UITextField.submitFromAccessory)
      else {
        print("missing localized Next")
        return
      }
      field.tintColor = pad == .numberPad ? .systemRed : .systemBlue
      guard !host.updateFieldAccessory(field, refreshing: true),
        toolbar.items?.last === button, toolbar.tintColor == field.tintColor
      else {
        print("unchanged hint replaced Next or lost tint")
        return
      }
      field.returnKeyType = .done
      _ = host.updateFieldAccessory(field, refreshing: true)
      guard field.inputAccessoryView === toolbar, let end = toolbar.items?.last,
        end.title == done.title, end.accessibilityLabel == done.accessibilityLabel,
        end.target === field, end.action == button.action
      else {
        print("missing focused Done")
        return
      }
      field.returnKeyType = .next
      _ = host.updateFieldAccessory(field, refreshing: true)
      guard field.inputAccessoryView === toolbar, toolbar.items?.last?.title == next,
        toolbar.items?.last?.accessibilityLabel == next
      else {
        print("missing focused Next")
        return
      }
      field.textContentType = .oneTimeCode
      _ = host.updateFieldAccessory(field, refreshing: false)
      guard field.inputAccessoryView == nil,
        field.inputAssistantItem.trailingBarButtonGroups == shortcuts
      else {
        print("unexpected OTP toolbar")
        return
      }
    }
    field.textContentType = nil
    field.keyboardType = .decimalPad
    field.tag = 1
    for idiom in [UIUserInterfaceIdiom.phone, .pad] {
      field.idiom = idiom
      guard host.updateFieldAccessory(field, refreshing: true),
        let items = (field.inputAccessoryView as? UIToolbar)?.items,
        items.first?.action == #selector(UITextField.insertMinus),
        items.first?.accessibilityLabel?.isEmpty == false,
        (items.last?.action == #selector(UITextField.submitFromAccessory)) == (idiom == .phone),
        !host.updateFieldAccessory(field, refreshing: true)
      else {
        print("wrong number toolbar for \(idiom.rawValue)")
        return
      }
    }
    print("accessory-ok")
  }
}
