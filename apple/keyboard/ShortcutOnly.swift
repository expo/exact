extension Snapshot {
  // The command has no box of its own. Its parent must still participate in layout.
  fileprivate func isShortcutOnly(_ id: UInt32) -> Bool {
    guard let parent = UInt32(exactly: parent(id)).flatMap({ node($0) }),
      parent.width > 0 || parent.height > 0
    else { return false }
    let placement = stringBytes {
      exact_snapshot_side_text(raw, SceneTable.menucommand.rawValue, UInt64(id), $0)
    }
    return placement.hasPrefix("13:shortcut only")
  }
}
