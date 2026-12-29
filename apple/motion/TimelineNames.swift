struct TimelineBinding {
  let timeline: MotionTimeline
  let specs: [MotionAnimSpec]
}

@MainActor func timelineResolver(_ rows: [UInt32: TimelineBinding], _ snapshot: Snapshot)
  -> (UInt32, UInt32) -> UInt32?
{
  func scopes(_ id: UInt32, _ name: UInt32) -> Bool {
    guard let scope = rows[id]?.timeline.scope else { return false }
    return scope.first == 0 || scope.contains(name)
  }
  // A name exported by two descendants is inactive. A nested scope
  // shields its own sources from an outer scope with the same name.
  var exported: [UInt32: [UInt32: [UInt32]]] = [:]
  func export(_ id: UInt32, _ name: UInt32) {
    guard name != 0 else { return }
    var parent = snapshot.parent(id)
    while let node = UInt32(exactly: parent) {
      if scopes(node, name) {
        exported[node, default: [:]][name, default: []].append(id)
        break
      }
      parent = snapshot.parent(node)
    }
  }
  for (id, row) in rows {
    export(id, row.timeline.source)
    if let view = row.timeline.view, view.name != row.timeline.source {
      export(id, view.name)
    }
  }
  func resolve(_ id: UInt32, _ name: UInt32) -> UInt32? {
    var cursor = Int64(id)
    while let node = UInt32(exactly: cursor) {
      if rows[node]?.timeline.source == name || rows[node]?.timeline.view?.name == name {
        return node
      }
      if scopes(node, name) {
        guard let ids = exported[node]?[name], ids.count == 1 else { return nil }
        return ids[0]
      }
      cursor = snapshot.parent(node)
    }
    return nil
  }
  return resolve
}

extension MotionTimeline {
  func dragProgress(_ at: Double) -> Double? {
    // A drag has no length to take a percentage of.
    guard percentMask == 0 else { return nil }
    let (a, b) = (Double(start), Double(end))
    // A descending range runs forwards as the drag moves left or up.
    return a == b ? (at < a ? -1 : 1) : (at - a) / (b - a)
  }
}
