import Foundation

extension Snapshot {
  func apply(_ revision: Revision) throws { try applyRows(revision) }
  var nodes: [ExactSceneNode] {
    sceneNodes({ exact_snapshot_all(raw, $0) }, { exact_snapshot_node(raw, $0) })
  }
  #if APPEARANCE
    func tier(_ n: ExactSceneNode) -> SceneTier {
      if n.flags & SceneFlag.stickyTopHeader != 0 || n.tier == .view { return .view }
      let base = baseTier(n, liveTables)
      if base != .view, n.kind == SceneKind.box.rawValue {
        if let container = node(parent(n.node)), container.flags & SceneFlag.scrolls != 0 {
          return .view
        }
        if hasDropShadow(n.node) {
          return .view
        }
      }
      return base
    }
    private func hasDropShadow(_ id: UInt32) -> Bool {
      guard row(id, .boxshadow) as ExactSceneBoxShadow? != nil else { return false }
      let wire = stringBytes {
        exact_snapshot_side_text(raw, SceneTable.boxshadow.rawValue, UInt64(id), $0)
      }
      guard let data = Data(base64Encoded: wire), data.count >= 6 else { return false }
      guard data[0] == 0x45, data[1] == 0x58, data[2] == 0x53, data[3] == 0x48, data[4] == 1 else {
        return false
      }
      let count = Int(data[5])
      guard count >= 1, count <= 8, data.count == 6 + count * 25 else { return false }
      for i in 0..<count where (data[6 + i * 25] & 2) != 0 { return true }
      return false
    }
  #endif
  /// The node is `display: none`: it and its subtree draw nothing.
  func displayNone(_ id: UInt32) -> Bool {
    let authored: ExactSceneAuthored? = row(id, .authored)
    return (authored?.state ?? 0) & ExactSceneAuthored.displayNone != 0
  }
  func updateGrid(_ revision: Revision, _ scale: CGFloat, _ geometry: inout [UInt32]) {
    var count = 0
    let changed = geometry.withUnsafeBufferPointer {
      exact_snapshot_grid_update(raw, revision.raw, scale, $0.baseAddress, $0.count, &count)
    }
    if count > 0 { geometry.append(contentsOf: UnsafeBufferPointer(start: changed, count: count)) }
  }
  func pixelRect(_ box: CGRect, in parent: Int64) -> CGRect {
    let r = exact_snapshot_pixel_rect(
      raw, parent,
      ExactPixelRect(x: box.origin.x, y: box.origin.y, width: box.width, height: box.height))
    return CGRect(x: r.x, y: r.y, width: r.width, height: r.height)
  }
}
