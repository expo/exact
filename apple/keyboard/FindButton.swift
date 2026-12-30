// UIKit sends find: up the responder chain. A text view with Find gets it first.
extension ScreenController {
  fileprivate var findButton: UIKeyCommand? {
    Self.shortcuts([self]).first {
      $0.input == "f" && $0.modifierFlags == .command && resolve($0) != nil
    }
  }

  override func find(_ sender: Any?) {
    if let findButton { activateShortcut(findButton) }
  }
}
