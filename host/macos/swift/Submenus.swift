// Only a placed button that opens a menu keeps the nodes its rows depend on.
private final class MacBarSubmenu: NSMenu {
  var observed = Set<UInt32>()
  var root: UInt32 = 0
  var generation: UInt32 = 0
}

private struct MacBarRow: Equatable {
  let generation: UInt32
  let chord: MacKeyChord?
}

extension MacMenuHost {
  @MainActor func syncSubmenus(
    _ snapshot: Snapshot, changed: Set<UInt32>? = nil, removed: [UInt32] = [],
    installing: Bool = true
  ) {
    var keysChanged = false
    for (id, item) in mounted {
      let menu = item.submenu as? MacBarSubmenu
      if let changed, !changed.contains(id),
        menu?.observed.isDisjoint(with: changed) != false,
        menu?.observed.isDisjoint(with: removed) != false
      {
        continue
      }
      var observed = Set<UInt32>()
      if syncSubmenu(item, snapshot, [], &observed) { keysChanged = true }
      (item.submenu as? MacBarSubmenu)?.observed = observed
    }
    if keysChanged, !installing { refreshMenuKeys() }
  }

  // Keep the menu and its unchanged rows mounted while AppKit tracks a selection.
  @MainActor private func syncSubmenu(
    _ owner: NSMenuItem, _ snapshot: Snapshot, _ ancestors: Set<UInt32>,
    _ observed: inout Set<UInt32>
  ) -> Bool {
    guard let root = macSubmenu(snapshot, UInt32(owner.tag)), !ancestors.contains(root),
      let node = snapshot.node(root)
    else {
      guard owner.submenu != nil else { return false }
      owner.submenu = nil
      return true
    }
    let menu = owner.submenu as? MacBarSubmenu ?? MacBarSubmenu(title: owner.title)
    var changed = false
    if menu.root != root || menu.generation != node.generation {
      menu.removeAllItems()
      menu.root = root
      menu.generation = node.generation
      changed = true
    }
    if owner.submenu == nil {
      menu.autoenablesItems = false
      owner.submenu = menu
    }
    if menu.title != owner.title { menu.title = owner.title }
    let path = ancestors.union([root])
    let nodes = snapshot.subtree([root])
    observed.formUnion(nodes)
    let rows = collectAppContextMenuItems(snapshot, root, submenus: true, nodes: nodes)
    var index = 0
    var group: UInt32?
    func current() -> NSMenuItem? {
      index < menu.numberOfItems ? menu.item(at: index) : nil
    }
    for row in rows {
      if row.nodeId == 0 {
        if current()?.isSeparatorItem != true { menu.insertItem(.separator(), at: index) }
        index += 1
        continue
      }
      if let header = macMenuHeader(snapshot, row.nodeId, &group) {
        if current()?.tag != header.tag || current()?.title != header.title {
          menu.insertItem(header, at: index)
        }
        index += 1
      }
      guard let node = snapshot.node(row.nodeId) else { continue }
      let keys = snapshot.sideText(row.nodeId, .shortcut)
      let chord = macMenuChord(
        keys.split(whereSeparator: \.isWhitespace).compactMap { MacKeyChord.parse(String($0)) })
      let link = MacBarRow(generation: node.generation, chord: chord)
      let item: NSMenuItem
      if let old = current(), old.tag == Int(row.nodeId),
        old.representedObject as? MacBarRow == link
      {
        item = old
      } else {
        item = NSMenuItem(
          title: row.title, action: #selector(handleProjectedMenuItem(_:)), keyEquivalent: "")
        item.target = self
        item.tag = Int(row.nodeId)
        item.keyEquivalentModifierMask = chord?.modifiers ?? []
        item.representedObject = link
        menu.insertItem(item, at: index)
        changed = true
      }
      if item.title != row.title { item.title = row.title }
      if item.isEnabled != row.enabled { item.isEnabled = row.enabled }
      let state: NSControl.StateValue = row.checked ? .on : .off
      if item.state != state { item.state = state }
      if syncSubmenu(item, snapshot, path, &observed) { changed = true }
      index += 1
    }
    while menu.numberOfItems > index {
      menu.removeItem(at: index)
      changed = true
    }
    return changed
  }
}

@MainActor func macSubmenuKeys(_ item: NSMenuItem, _ register: (MacKeyChord, NSMenuItem) -> Void) {
  guard let menu = item.submenu as? MacBarSubmenu else { return }
  for child in menu.items {
    if let chord = (child.representedObject as? MacBarRow)?.chord { register(chord, child) }
    macSubmenuKeys(child, register)
  }
}

func macSubmenuAttached(_ item: NSMenuItem, _ snapshot: Snapshot, _ main: NSMenu) -> Bool {
  var row = item
  while let menu = row.menu as? MacBarSubmenu {
    guard let link = row.representedObject as? MacBarRow, row.isEnabled,
      snapshot.node(UInt32(row.tag))?.generation == link.generation,
      snapshot.node(menu.root)?.generation == menu.generation,
      let parent = row.parent, parent.isEnabled,
      macSubmenu(snapshot, UInt32(parent.tag)) == menu.root
    else { return false }
    row = parent
  }
  return row.menu?.supermenu === main
}
