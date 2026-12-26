import CoreGraphics

/// A scroller that rests at a stop stays there when its size or content changes (CSS Scroll
/// Snap 1, section 6.3).
@MainActor struct SnapRests {
  private var areas: [UInt32: (generation: UInt32?, x: UInt32?, y: UInt32?)] = [:]

  /// Reads the scrollers before `revision` applies.
  init(_ host: SessionView, _ snapshot: Snapshot, _ revision: Revision) {
    guard revision.header.whole == 0 else { return }
    let removed = revision.removals.filter {
      $0.table == SceneTable.snaparea.rawValue || $0.table == SceneTable.node.rawValue
    }.compactMap { snapshot.snapAreas.owner[UInt32(truncatingIfNeeded: $0.key)] }
    let changed = revision.nodes.map(\.node) + revision.snapports.map(\.node)
    for id in changed + revision.snapareas.map(\.owner) + removed where areas[id] == nil {
      guard let port: ExactSceneSnapPort = snapshot.row(id, .snapport),
        let rest = snapRest(host, snapshot, id)
      else { continue }
      func area(_ vertical: Bool) -> UInt32? {
        snapshot.snapAreas.resting(
          id, port, vertical, at: rest.at, range: rest.range, visible: rest.visible)
      }
      areas[id] = (
        snapshot.node(id)?.generation, area(false), rest.placesRows ? nil : area(true)
      )
    }
  }

  /// These views show another visit, which starts at its own start.
  mutating func restart(_ renewed: [UInt32]) {
    for id in renewed { areas[id] = nil }
  }

  func restore(_ host: SessionView, _ snapshot: Snapshot) {
    for (id, area) in areas {
      guard area.generation == snapshot.node(id)?.generation,
        let port: ExactSceneSnapPort = snapshot.row(id, .snapport),
        let rest = snapRest(host, snapshot, id)
      else { continue }
      func place(_ vertical: Bool, _ node: UInt32?) -> CGFloat {
        guard let node else { return vertical ? rest.at.y : rest.at.x }
        return snapshot.snapAreas.offset(
          id, port, vertical, resting: node, near: rest.at, range: rest.range,
          visible: rest.visible)
      }
      let offset = CGPoint(x: place(false, area.x), y: place(true, area.y))
      // A host rounds an offset to pixels.
      if max(abs(offset.x - rest.at.x), abs(offset.y - rest.at.y)) > 0.5 {
        moveSnap(host, id, to: offset)
      }
    }
  }
}
