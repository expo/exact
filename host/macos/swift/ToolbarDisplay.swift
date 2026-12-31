import AppKit

/// Observe the saved toolbar. The page toolbar mirrors its mode in both directions.
class MacToolbarDisplay: NSToolbar {
  private var observation: NSKeyValueObservation?
  private var target: (id: UInt32, generation: UInt32)?
  private var reported: DisplayMode?

  @MainActor func reportChanges(_ id: UInt32, _ scene: Snapshot) {
    guard let generation = scene.node(id)?.generation,
      target?.id != id || target?.generation != generation
    else { return }
    target = (id, generation)
    reported = nil
    observation = observe(\.displayMode, options: [.initial, .new]) { bar, _ in
      // Let AppKit finish restoration and the host finish presenting the scene.
      DispatchQueue.main.async { [weak bar] in
        guard let bar, let owner = bar.delegate as? MacToolbarHost, owner.savedToolbar === bar,
          let host = owner.host,
          let session = host.session, let snapshot = host.snapshot,
          let target = bar.target, snapshot.node(target.id)?.generation == target.generation,
          bar.reported != bar.displayMode
        else { return }
        let value =
          switch bar.displayMode {
          case .iconAndLabel: "both"
          case .labelOnly: "labels"
          default: "icons"
          }
        let input = ExactSceneTarget(
          revision: snapshot.header.revision, node: target.id, generation: target.generation)
        if postAppNativeEvent(
          session, input, SceneNativeEvent.controlchange.rawValue, value, snapshot)
        {
          bar.reported = bar.displayMode
          host.take()
        }
      }
    }
  }
}
