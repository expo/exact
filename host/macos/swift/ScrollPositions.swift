extension ScrollPositionWrites {
  @MainActor func apply(_ host: SessionView) {
    for row in writes {
      guard let scroll = host.views[row.node] as? SceneScrollView,
        let generation = host.snapshot?.node(row.node)?.generation
      else { continue }
      let pending = scroll.deferredWrite.flatMap { $0.generation == generation ? $0.axes : nil }
      scroll.deferredWrite = (generation, row.axes | (pending ?? 0), Self.move)
      scroll.applyDeferredWrite(resuming: pending != nil)
    }
  }

  @MainActor private static func move(_ scroll: SceneScrollView, _ axes: UInt32) {
    guard let host = scroll.host,
      var row: ExactSceneScrollPosition = host.snapshot?.row(scroll.nodeId, .scrollposition)
    else { return }
    row.axes &= axes
    let clip = scroll.contentView
    let next = row.target(from: clip.bounds.origin, in: clip.scrollRange)
    guard next != clip.bounds.origin else { return }
    clip.scroll(to: next)
    scroll.reflectScrolledClipView(clip)
    host.scrollReports.needsFlushAfterDrain = true
  }
}
