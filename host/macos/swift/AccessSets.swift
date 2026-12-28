import AppKit

func macCollectionRole(_ role: SceneRole) -> Bool {
  role == .tree || role == .treeitem || role == .table || role == .grid || role == .row
}

func macCollectionElement(_ role: NSAccessibility.Role?) -> Bool {
  role == .outline || role == .table || role == .row
}

@MainActor func applyMacAccessSet(_ view: NSView, _ scene: Snapshot, _ id: UInt32) {
  let role = scene.role(id)
  switch role {
  case .table, .grid:
    let facts: ExactSceneAccessSet? = scene.row(id, .accessset)
    // The scene uses the two negative totals for unknown and omitted counts.
    func count(_ value: UInt32?) -> Int {
      guard let value, value <= Int32.max else { return 0 }
      return Int(value)
    }
    view.setAccessibilityRowCount(count(facts?.rows))
    view.setAccessibilityColumnCount(count(facts?.columns))
  case .row, .treeitem:
    let facts: ExactSceneAccessSet? = scene.row(id, .accessset)
    let position = role == .row ? facts?.row : facts?.position
    view.setAccessibilityIndex(max(0, Int(position ?? 0) - 1))
    guard role == .treeitem else { return }
    var level = 0
    var parent = scene.parent(id)
    while let ancestor = UInt32(exactly: parent) {
      let enclosing = scene.role(ancestor)
      if enclosing == .tree { break }
      if enclosing == .treeitem { level += 1 }
      parent = scene.parent(ancestor)
    }
    let authored: ExactSceneAuthored? = scene.row(id, .authored)
    view.setAccessibilityDisclosureLevel(level)
    view.setAccessibilityDisclosed((authored?.state ?? 0) & macTreeExpanded != 0)
  default: break
  }
}
