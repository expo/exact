extension Snapshot {
  /// The `-exact-menu="selection"` buttons of an editor, each with its state flags. The compiler
  /// admits them only directly after the editor that they name (LLP 1253.001 D1).
  func selectionActions(after editor: UInt32) -> [(button: ExactSceneNode, flags: UInt32)] {
    guard let parent = UInt32(exactly: parent(editor)) else { return [] }
    var actions = [(button: ExactSceneNode, flags: UInt32)]()
    for id in children(parent).drop(while: { $0 != editor }).dropFirst() {
      // The side text starts with the length of the placement.
      let spec = stringBytes {
        exact_snapshot_side_text(raw, SceneTable.menucommand.rawValue, UInt64(id), $0)
      }
      guard let row: ExactSceneMenuCommand = row(id, .menucommand), spec.hasPrefix("9:selection")
      else { break }
      guard let button = node(id), button.width > 0 || button.height > 0 else { continue }
      actions.append((button, row.flags))
    }
    return actions
  }

  func selectionEditor(before button: UInt32) -> UInt32? {
    guard row(button, .menucommand) as ExactSceneMenuCommand? != nil,
      let parent = UInt32(exactly: parent(button))
    else { return nil }
    return children(parent).first { sibling in
      selectionActions(after: sibling).contains { $0.button.node == button }
    }
  }

  func runs(_ button: ExactSceneNode) -> Bool {
    acceptsTarget(button.node, generation: button.generation)
      && (node(button.node)?.flags ?? SceneFlag.disabled) & SceneFlag.disabled == 0
  }
}
