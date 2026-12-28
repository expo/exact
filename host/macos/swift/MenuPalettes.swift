import AppKit

/// Move a complete group together. A missing image leaves every labeled item in place.
func macMenuPalettes(_ scene: Snapshot, _ owner: UInt32, _ menu: NSMenu) {
  guard #available(macOS 14, *) else { return }
  // Context menus can have section headers between the authored rows.
  let items = menu.items
  let ids = items.map { UInt32(exactly: $0.tag) }
  func symbol(_ id: UInt32) -> NSImage? {
    for child in scene.children(id) {
      guard let source: ExactSceneImageSource = scene.row(child, .imagesource),
        source.kind == 2,
        !scene.displayNone(child)
      else { continue }
      let name = scene.sideText(child, .imagesource)
      return macTemplateIcon(name, 18)
        ?? symbolNamed(name) { NSImage(systemSymbolName: $0, accessibilityDescription: nil) }
    }
    return nil
  }
  for group in scene.children(owner) where scene.role(group) == .group && !scene.displayNone(group)
  {
    guard let state: ExactSceneAuthored = scene.row(group, .authored),
      state.state & macHorizontalGroup != 0
    else { continue }
    let rows = scene.children(group).filter {
      !scene.displayNone($0) && scene.node($0)?.kind != SceneKind.text.rawValue
    }
    guard rows.count >= 2,
      rows.allSatisfy({
        scene.role($0) == .menuitemradio && (!scene.name($0).isEmpty || !scene.text($0).isEmpty)
      }),
      let start = ids.firstIndex(of: rows[0]), ids[start...].starts(with: rows, by: { $0 == $1 })
    else { continue }
    let images = rows.compactMap(symbol)
    let choices = items[start..<(start + rows.count)]
    guard images.count == rows.count, choices.allSatisfy({ $0.submenu == nil })
    else { continue }
    let title = scene.name(group)
    let palette = NSMenu(title: title)
    palette.autoenablesItems = false
    palette.presentationStyle = .palette
    palette.selectionMode = .selectOne
    let parent = NSMenuItem(title: title, action: nil, keyEquivalent: "")
    parent.submenu = palette
    menu.insertItem(parent, at: menu.index(of: items[start]))
    for (item, image) in zip(choices, images) {
      menu.removeItem(item)
      item.image = image
      item.setAccessibilityLabel(item.title)
      palette.addItem(item)
    }
  }
}
