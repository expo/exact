struct MacDeferredWrites {
  var views: NSHashTable<SceneScrollView>?
  func remove(_ scroll: SceneScrollView) { views?.remove(scroll) }
}

extension ScrollPositionWrites {
  @MainActor func apply(_ host: SessionView, _ revision: Revision) {
    for row in writes {
      guard let scroll = host.views[row.node] as? SceneScrollView,
        let generation = host.snapshot?.node(row.node)?.generation
      else { continue }
      let pending = scroll.deferredWrite.flatMap { $0.generation == generation ? $0.axes : nil }
      scroll.deferredWrite = (generation, row.axes | (pending ?? 0), Self.move)
      scroll.applyDeferredWrite(resuming: pending != nil)
      if macosHasRouter, scroll.deferredWrite != nil {
        if host.deferredWrites.views == nil { host.deferredWrites.views = .weakObjects() }
        host.deferredWrites.views?.add(scroll)
      }
    }
    // A split can uncover an unchanged scroller without placing it again.
    if let pending = host.deferredWrites.views, pending.count > 0,
      revision.header.tables & (1 << SceneTable.entry.rawValue) != 0
    {
      for scroll in pending.allObjects { scroll.applyDeferredWrite() }
    }
  }

  @MainActor private static func move(_ scroll: SceneScrollView, _ axes: UInt32) {
    guard let host = scroll.host,
      var row: ExactSceneScrollPosition = host.snapshot?.row(scroll.nodeId, .scrollposition)
    else { return }
    row.axes &= axes
    let clip = scroll.contentView
    let range = clip.scrollRange
    var next = row.target(from: clip.bounds.origin, in: range)
    if row.axes & 2 != 0 {
      let scale = host.window?.backingScaleFactor ?? host.textScale
      next.y = scroll.requestedTop(next.y, in: range, scale: scale)
    }
    guard next != clip.bounds.origin else { return }
    scroll.moveClip(to: next)
    host.scrollReports.needsFlushAfterDrain = true
  }
}
