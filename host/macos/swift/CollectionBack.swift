private let macCollectionBackEnabled =
  !(Bundle.main.object(forInfoDictionaryKey: "ExactMenuRemove") as? String ?? "")
  .split(whereSeparator: \.isWhitespace).contains("back")

@MainActor func appMenuAllowsBack(_ host: SessionView) -> Bool {
  macCollectionBackEnabled && macModalDialog(host) == nil
}

@MainActor func addMacCollectionBack(to menu: NSMenu) {
  guard macCollectionBackEnabled else { return }
  menu.addItem(
    withTitle: macMenuTitle("Back"), action: #selector(SessionView.collectionBack(_:)),
    keyEquivalent: "[")
}

extension SessionView {
  fileprivate var canGoBack: Bool {
    !retired && routeRoots.backAllowed && routeRoots.showBack && !routeSheets.transitioning
      && appMenuAllowsBack(self)
  }

  @objc func collectionBack(_ sender: NSMenuItem) {
    if canGoBack { _ = performNavigationBack() }
  }
}
