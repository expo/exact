// A gesture or an inert ancestor can outlive the view that requested a position.
struct MacDeferredWrites {
  final class Write {
    let generation, axes: UInt32

    let smooth: Bool

    init(_ generation: UInt32, _ axes: UInt32, _ smooth: Bool) {
      self.smooth = smooth
      self.generation = generation
      self.axes = axes
    }
  }

  private(set) var views: NSMapTable<SceneScrollView, Write>?

  subscript(_ scroll: SceneScrollView) -> Write? { views?.object(forKey: scroll) }

  mutating func hold(
    _ scroll: SceneScrollView, generation: UInt32, axes: UInt32, smooth: Bool = false
  ) {
    if views == nil { views = .weakToStrongObjects() }
    views?.setObject(Write(generation, axes, smooth), forKey: scroll)
  }

  func remove(_ scroll: SceneScrollView) { views?.removeObject(forKey: scroll) }

  @MainActor func resume(_ scroll: SceneScrollView) {
    guard let write = self[scroll], !scroll.isLiveScrolling,
      let host = scroll.host, let snapshot = host.snapshot, !snapshot.inert(scroll.nodeId)
    else { return }
    remove(scroll)
    guard host.views[scroll.nodeId] === scroll,
      snapshot.node(scroll.nodeId)?.generation == write.generation
    else { return }
    ScrollPositionWrites.move(scroll, write.axes, smooth: write.smooth)
    scroll.reportResumedClip()
  }
}
