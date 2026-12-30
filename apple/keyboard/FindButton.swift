// UIKit sends find: up the responder chain. A text view with Find gets it first.
extension ScreenController {
  override func find(_ sender: Any?) {
    if let key = Self.shortcuts([self]).first(where: {
      $0.input == "f" && $0.modifierFlags == .command && resolve($0) != nil
    }) {
      activateShortcut(key)
    }
  }
}
