import UIKit

/// UIKit draws a control at its own size, also one that has no box in the page, as with
/// `display: none`. A pressable box and a field draw only inside their bounds.
@MainActor func lacksBox(_ view: UIView, _ node: ExactSceneNode?) -> Bool {
  guard view is UIControl, let node, node.width == 0, node.height == 0 else { return false }
  return node.kind != SceneKind.pressable.rawValue && node.kind != SceneKind.field.rawValue
}

@MainActor func hideWithoutBox(_ host: SessionView, _ view: UIView, _ id: UInt32) {
  let hidden = lacksBox(view, host.snapshot?.node(id))
  if view.isHidden != hidden, hidden || !isCovered(host, id) { view.isHidden = hidden }
}
private func isCovered(_: some UIView, _: UInt32) -> Bool { false }
