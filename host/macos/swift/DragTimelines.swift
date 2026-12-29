extension MacTimelines {
  func refresh(_ host: SessionView) {
    guard let scene = host.snapshot else { return }
    for source in targets.keys where rows[source]?.timeline.drag == true {
      let gesture: ExactSceneGesture? = scene.row(source, .gesture)
      let x = gesture.map { CGFloat($0.tx) + host.swiped(.zero, source, scene).origin.x }
      follow(source, x ?? 0, host)
    }
  }

  func follow(_ source: UInt32, _ x: CGFloat, _ host: SessionView) {
    guard rows[source]?.timeline.drag == true, let consumers = targets[source] else { return }
    for (id, view) in consumers where view == nil {
      host.fades.seek(id, rows[id]?.timeline.dragProgress(Double(x)), byFinger: true)
    }
  }
}

@MainActor func refreshMacSwipes(_ host: SessionView) {
  host.fades.timelines.refresh(host)
}

@MainActor func followMacSwipe(_ host: SessionView, _ id: UInt32, _ x: CGFloat) {
  host.fades.timelines.follow(id, x, host)
}
