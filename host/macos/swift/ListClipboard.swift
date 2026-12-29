import AppKit

extension FlippedDocumentView {
  // AppKit asks the responder chain for the standard Edit items. A list supplies
  // the same command as its context menu, without a second menu bar item.
  func offersListEdit(_ action: Selector) -> Bool? {
    switch action {
    case #selector(NSText.copy(_:)): return listCommand("Meta+C") != nil
    case #selector(NSText.cut(_:)): return listCommand("Meta+X") != nil
    default: return nil
    }
  }

  private func listCommand(_ key: String) -> UInt32? {
    guard let host = scrollOwner?.host, let scene = host.snapshot,
      macInputWindow(host)?.firstResponder === self,
      let menus = host.menuHostStorage as? MacMenuHost,
      let chord = MacKeyChord.parse(key), let nodes = menus.shortcutIndex[chord]
    else { return nil }
    return macKeyOwners(host, nodes, scene).first {
      takesListKeys(scene, $0) && macListAllows(menus, scene, $0)
    }
  }

  @objc func copy(_ sender: Any?) { pressListCommand("Meta+C") }
  @objc func cut(_ sender: Any?) { pressListCommand("Meta+X") }

  private func pressListCommand(_ key: String) {
    guard let id = listCommand(key) else { return }
    _ = scrollOwner?.host?.performAccessiblePress(id, shortcut: true)
  }
}
