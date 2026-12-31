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
    observation = observe(\.displayMode, options: [.new]) { bar, _ in
      DispatchQueue.main.async { [weak bar] in bar?.reportMode() }
    }
  }

  // Retry after presentation if restoration or a cover prevented the last report.
  @MainActor func reportPendingMode() {
    guard target != nil, reported != displayMode else { return }
    DispatchQueue.main.async { [weak self] in self?.reportMode() }
  }

  @MainActor private func reportMode() {
    guard reported != displayMode, let target, let owner = delegate as? MacToolbarHost,
      owner.savedToolbar === self, let host = owner.host,
      let session = host.session, let snapshot = host.snapshot,
      let row = snapshot.node(target.id), row.generation == target.generation,
      row.flags & (SceneFlag.disabled | SceneFlag.authoredInert) == 0,
      macHeaderCovered(snapshot, target.id),
      let parent = UInt32(exactly: snapshot.parent(target.id)), !snapshot.inert(parent)
    else { return }
    let value =
      switch displayMode {
      case .iconAndLabel: "both"
      case .labelOnly: "labels"
      default: "icons"
      }
    let input = ExactSceneTarget(
      revision: snapshot.header.revision, node: target.id, generation: target.generation)
    if postAppNativeEvent(session, input, SceneNativeEvent.controlchange.rawValue, value, snapshot)
    {
      reported = displayMode
      host.take()
    }
  }
}
