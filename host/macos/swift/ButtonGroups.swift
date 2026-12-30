/// A named horizontal row of actions can own a submenu. Choices keep their checkmarks.
func macButtonGroup(_ scene: Snapshot, _ id: UInt32) -> (title: String, state: UInt32, count: Int)?
{
  guard let row: ExactSceneAuthored = scene.row(id, .authored),
    row.state & macHorizontalGroup != 0, let _: ExactSceneLabel = scene.row(id, .label)
  else { return nil }
  let title = scene.name(id)
  guard !title.allSatisfy(\.isWhitespace) else { return nil }
  var count = 0
  for child in scene.children(id) where !scene.displayNone(child) {
    let role = scene.role(child)
    guard let kind = scene.node(child)?.kind,
      kind == SceneKind.button.rawValue || kind == SceneKind.pressable.rawValue,
      role != .link, role != .menuitemradio, role != .menuitemcheckbox
    else { return nil }
    count += 1
  }
  return count > 0 ? (title, row.state, count) : nil
}
