// The iPad menu sends find: down the responder chain. An editor with Find gets it first.
extension ScreenController {
  override func find(_ sender: Any?) {
    guard usesShortcutMenu,
      let key = Self.shortcuts([self]).first(where: {
        $0.input == "f" && $0.modifierFlags == .command && resolve($0) != nil
      })
    else { return super.find(sender) }
    activateShortcut(key)
  }
}
