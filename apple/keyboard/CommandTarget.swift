import UIKit

extension Snapshot {
  @MainActor func inCommandPresentation(_ host: SessionView?, _ id: UInt32) -> Bool {
    #if ALERTS
      if let dialogs = host?.dialogues {
        let path = sequence(first: id) { UInt32(exactly: self.parent($0)) }
        return dialogs.hearsShortcuts(path.first { dialogs.row($0) != nil })
      }
    #endif
    return true
  }

  @MainActor func commandTarget(
    _ host: SessionView?, _ id: UInt32, generation: UInt32
  ) -> ExactSceneNode? {
    guard let node = node(id),
      node.flags & (SceneFlag.pressable | SceneFlag.disabled) == SceneFlag.pressable,
      acceptsTarget(id, generation: generation), inCommandPresentation(host, id)
    else { return nil }
    return node
  }
}
