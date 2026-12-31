@MainActor func addMacCollectionBack(to menu: NSMenu) {
  let removed = Bundle.main.object(forInfoDictionaryKey: "ExactMenuRemove") as? String
  guard removed?.split(whereSeparator: \.isWhitespace).contains("back") != true else { return }
  menu.addItem(
    withTitle: macMenuTitle("Back"), action: #selector(SessionView.collectionBack(_:)),
    keyEquivalent: "[")
}

extension SessionView: NSMenuItemValidation {
  func validateMenuItem(_ item: NSMenuItem) -> Bool {
    guard item.action == #selector(collectionBack(_:)) else { return true }
    return !retired && routeRoots.backAllowed && routeRoots.showBack && !routeSheets.transitioning
  }

  @objc func collectionBack(_ sender: NSMenuItem) {
    if validateMenuItem(sender) { _ = performNavigationBack() }
  }
}
