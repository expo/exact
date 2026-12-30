import UIKit

@MainActor func listCopyButton(_ scene: Snapshot, _ list: UInt32, enabled: Bool = true)
  -> ExactSceneNode?
{
  guard let menu: ExactSceneContextMenu = scene.row(list, .contextmenu) else { return nil }
  func find(_ parent: UInt32) -> ExactSceneNode? {
    for id in scene.children(parent) where !menuHidden(scene, id) {
      if let command: ExactSceneMenuCommand = scene.row(id, .menucommand), command.flags & 4 != 0,
        let node = scene.node(id),
        !enabled
          || command.flags & 1 == 0 && scene.acceptsTarget(id, generation: node.generation),
        Shortcut.read(scene, id).contains(where: { $0.input == "c" && $0.flags == .command })
      {
        return node
      }
      if let nested = find(id) { return nested }
    }
    return nil
  }
  return find(menu.target)
}
