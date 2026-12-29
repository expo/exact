import UIKit

/// A list owns the menu. Its mounted rows own the interactions so that a hold
/// captures one row's identity and a recycled view invalidates the opening.
@MainActor func menuOwner(_: SessionView, _ scene: Snapshot, _ id: UInt32) -> UInt32? {
  guard let node = scene.node(id), node.flags & SceneFlag.nativeContextMenu != 0 else {
    return id
  }
  if node.kind == SceneKind.scroll.rawValue && scene.role(id) == .list { return nil }
  guard let wrapper = UInt32(exactly: scene.parent(id)),
    let list = UInt32(exactly: scene.parent(wrapper)), scene.role(list) == .list,
    let _: ExactSceneContextMenu = scene.row(list, .contextmenu)
  else { return id }
  return list
}
