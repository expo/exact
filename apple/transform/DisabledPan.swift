import UIKit

@MainActor func disabledPanHit(_ view: UIView, _ event: UIEvent?) -> Bool {
  guard (event?.type ?? .touches) == .touches, !view.isHidden, !view.isUserInteractionEnabled,
    view.gestureRecognizers?.contains(where: { ($0 as? ScrollPolicyPan)?.policy.stopsPan == true })
      == true,
    let id = UInt32(exactly: view.tag)
  else { return false }
  for parent in sequence(first: view, next: \.superview) {
    guard let host = (parent as? SceneBox)?.host ?? (parent as? SessionView),
      host.views[id] === view, let scene = host.snapshot, let node = scene.node(id)
    else { continue }
    let effect: ExactSceneEffect? = scene.row(id, .effect)
    return node.flags & SceneFlag.disabled != 0 && !scene.inert(id) && effect?.interactive != 0
  }
  return false
}
