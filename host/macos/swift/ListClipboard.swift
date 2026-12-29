import AppKit

extension FlippedDocumentView {
  // AppKit asks the responder chain for the standard Edit items. A list supplies
  // the same command as its context menu, without a second menu bar item.
  func offersListEdit(_ action: Selector) -> Bool? {
    switch action {
    case #selector(NSText.copy(_:)): return listCommand(.copy)
    case #selector(NSText.cut(_:)): return listCommand(.cut)
    default: return nil
    }
  }

  @objc func copy(_ sender: Any?) { _ = listCommand(.copy, press: true) }
  @objc func cut(_ sender: Any?) { _ = listCommand(.cut, press: true) }

  private func listCommand(_ chord: MacKeyChord, press: Bool = false) -> Bool {
    guard let host = scrollOwner?.host, macInputWindow(host)?.firstResponder === self,
      let menus = host.menuHostStorage as? MacMenuHost
    else { return false }
    return menus.withShortcutOwner(chord) { host, scene, node in
      guard takesListKeys(scene, node.node), selectedCommandList(host, scene, node.node) != nil
      else { return false }
      return !press || host.performAccessiblePress(node.node, shortcut: true)
    }
  }
}
