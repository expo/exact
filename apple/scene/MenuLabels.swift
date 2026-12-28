import Foundation

/// A block stacks the two captions. An explicit row puts them in one title.
func menuLabels(_ snapshot: Snapshot, _ child: UInt32, fallback: String, hidden: (UInt32) -> Bool)
  -> (title: String, subtitle: String?)
{
  var texts: [String] = []
  for id in snapshot.children(child) {
    guard snapshot.node(id)?.kind == SceneKind.text.rawValue, !hidden(id) else { continue }
    let value = snapshot.text(id).trimmingCharacters(in: .whitespacesAndNewlines)
    if !value.isEmpty { texts.append(value) }
  }
  guard texts.count == 2 else {
    return (texts.isEmpty ? fallback : texts.joined(separator: " "), nil)
  }
  let face: ExactSceneButtonFace? = snapshot.row(child, .buttonface)
  if face?.image_placement == 1 || face?.image_placement == 2 {
    return (texts.joined(separator: " "), nil)
  }
  return (texts[0], texts[1])
}
