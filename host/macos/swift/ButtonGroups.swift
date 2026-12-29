/// A named horizontal row of actions can own a submenu. Choices keep their checkmarks.
func macButtonGroup(_ scene: Snapshot, _ id: UInt32) -> (title: String, state: UInt32)? {
  guard let row: ExactSceneAuthored = scene.row(id, .authored),
    row.state & macHorizontalGroup != 0, let _: ExactSceneLabel = scene.row(id, .label)
  else { return nil }
  let title = scene.name(id)
  guard !title.allSatisfy(\.isWhitespace) else { return nil }
  var found = false
  for child in scene.children(id) where !scene.displayNone(child) {
    guard scene.node(child)?.kind == SceneKind.button.rawValue,
      scene.role(child) != .menuitemradio, scene.role(child) != .menuitemcheckbox
    else { return nil }
    found = true
  }
  return found ? (title, row.state) : nil
}
