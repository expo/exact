typealias MacHoverPath = [ExactSceneTarget]

extension SessionView {
  var hoveredNode: UInt32? { hoverPath.first?.node }

  private func hoverTargets(_ hit: NSView?, _ snapshot: Snapshot) -> [ExactSceneTarget] {
    var view = hit
    var child: UInt32?
    while let current = view, current !== self {
      if child == nil {
        child =
          (current as? SceneLayerNode)?.nodeId ?? macScrollDocumentNode(current)
          ?? macHoverControlNode(current)
      }
      if macScrollIsLive(current) {
        child = macScrollDocumentContainer(current).flatMap(macScrollDocumentNode)
      }
      view = current.superview
    }
    // Native superviews skip layout groups. Their handlers still surround the hit.
    var path: [ExactSceneTarget] = []
    while let id = child {
      if let node = snapshot.node(id),
        node.flags & (SceneFlag.nativeHover | SceneFlag.disabled) == SceneFlag.nativeHover,
        !snapshot.inert(id), snapshotEffectRow(snapshot, id)?.interactive != 0
      {
        path.append(
          ExactSceneTarget(
            revision: snapshot.header.revision, node: id, generation: node.generation))
      }
      child = UInt32(exactly: snapshot.parent(id))
    }
    return path
  }

  @discardableResult func leaveHover(where leaves: (UInt32) -> Bool) -> Bool {
    guard !hoverPath.isEmpty, let session, let snapshot else { return false }
    var sent = false
    hoverPath.removeAll { old in
      guard leaves(old.node) else { return false }
      if snapshot.node(old.node)?.generation == old.generation {
        let target = ExactSceneTarget(
          revision: snapshot.header.revision, node: old.node, generation: old.generation)
        if postAppNativeEvent(session, target, SceneNativeEvent.hoverleave.rawValue, "", snapshot) {
          sent = true
        }
      }
      return true
    }
    return sent
  }

  func updateHover(_ hit: NSView?) {
    guard let session, let snapshot else { return }
    let next = hoverTargets(hit, snapshot)
    var sent = leaveHover { id in !next.contains { $0.node == id } }
    // Leave from the inside out and enter from the outside in on one displayed revision.
    for target in next.reversed()
    where !hoverPath.contains(where: {
      $0.node == target.node && $0.generation == target.generation
    }) {
      if postAppNativeEvent(session, target, SceneNativeEvent.hoverenter.rawValue, "", snapshot) {
        sent = true
      }
    }
    hoverPath = next
    if sent { take() }
  }
}
