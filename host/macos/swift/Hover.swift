typealias MacHoverPath = [ExactSceneTarget]

extension SessionView {
  var hoveredNode: UInt32? { hoverPath.first?.node }

  private func hoverTargets(
    _ hit: NSView?, _ run: UInt32?, _ snapshot: Snapshot
  ) -> [ExactSceneTarget] {
    guard let hit else { return [] }
    var child: UInt32?
    for view in Swift.sequence(first: hit, next: { $0.superview }) {
      if view === self { break }
      if macScrollIsLive(view) {
        child = macScrollDocumentContainer(view).flatMap(macScrollDocumentNode)
      } else if child == nil {
        child =
          (view as? SceneLayerNode)?.nodeId ?? macScrollDocumentNode(view)
          ?? macHoverControlNode(view)
      }
    }
    // Native superviews skip layout groups. Their handlers still surround the hit.
    guard let child = run ?? child else { return [] }
    let path = Swift.sequence(first: child) { UInt32(exactly: snapshot.parent($0)) }
    return path.compactMap { id in
      guard let node = snapshot.node(id),
        node.flags & SceneFlag.disabled == 0,
        node.flags & SceneFlag.nativeHover != 0 || hasHoverLook(snapshot, id),
        !snapshot.inert(id), snapshotEffectRow(snapshot, id)?.interactive != 0
      else { return nil }
      return ExactSceneTarget(
        revision: snapshot.header.revision, node: id, generation: node.generation)
    }
  }

  @discardableResult func leaveHover(
    _ point: NSPoint = .zero, _ event: NSEvent? = nil, where leaves: (UInt32) -> Bool
  ) -> Bool {
    guard !hoverPath.isEmpty, let session, let snapshot else { return false }
    var sent = false
    hoverPath.removeAll { old in
      guard leaves(old.node) else { return false }
      drawHover(self, old.node, false)
      if let node = snapshot.node(old.node), node.generation == old.generation,
        node.flags & SceneFlag.nativeHover != 0
      {
        let target = ExactSceneTarget(
          revision: snapshot.header.revision, node: old.node, generation: old.generation)
        let value = hoverBox(self, target.node, nil, snapshot, point, event, false)
        if postAppNativeEvent(
          session, target, SceneNativeEvent.hoverleave.rawValue, value, snapshot)
          || !macCoreOffMain
        {
          sent = true
        }
      }
      return true
    }
    return sent
  }

  func updateHover(_ hit: NSView?, _ point: NSPoint = .zero, _ event: NSEvent? = nil) {
    guard let session, let snapshot else { return }
    let run = hit.flatMap { macHoverRun($0, point) }
    let next = hoverTargets(hit, run?.element, snapshot)
    var sent = leaveHover(point, event) { id in !next.contains { $0.node == id } }
    // Leave from the inside out and enter from the outside in on one displayed revision.
    for target in next.reversed()
    where !hoverPath.contains(where: {
      $0.node == target.node && $0.generation == target.generation
    }) {
      drawHover(self, target.node, true)
      guard let node = snapshot.node(target.node), node.flags & SceneFlag.nativeHover != 0 else {
        continue
      }
      let box = hoverBox(self, target.node, run, snapshot, point, event, true)
      if postAppNativeEvent(session, target, SceneNativeEvent.hoverenter.rawValue, box, snapshot)
        || !macCoreOffMain
      {
        sent = true
      }
    }
    hoverPath = next
    if sent { take() }
  }
}

// An app that reads the event's box links the concrete overload.
@MainActor @inline(__always) private func hoverBox<T>(
  _: T, _: UInt32, _: MacHoverRun?, _: Snapshot, _: NSPoint, _: NSEvent?, _: Bool
)
  -> String
{ "" }

private func hasHoverLook<T>(_: T, _: UInt32) -> Bool { false }
@MainActor private func drawHover<T>(_: T, _: UInt32, _: Bool) {}
