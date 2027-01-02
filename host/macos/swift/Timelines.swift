@MainActor final class MacTimelines {
  fileprivate var rows: [UInt32: TimelineBinding] = [:]
  fileprivate var drags = MacDragTargets()
  fileprivate var scrolls = MacScrollTargets()

  func remove(_ id: UInt32) {
    rows[id] = nil
    drags.remove(id)
    scrolls.remove(id)
  }

  func update(_ id: UInt32, _ timeline: MotionTimeline?, _ specs: [MotionAnimSpec]) -> Bool {
    rows[id] = timeline.map { TimelineBinding(timeline: $0, specs: specs) }
    return (timeline?.consumer ?? 0) != 0
  }

  func drives(_ id: UInt32) -> Bool { (rows[id]?.timeline.consumer ?? 0) != 0 }

  func sync(_ host: SessionView, _ scene: Snapshot) {
    drags.reset()
    scrolls.reset()
    guard !rows.isEmpty else { return }
    let resolve = timelineResolver(rows, scene, host)
    for (id, row) in rows where row.timeline.consumer != 0 {
      if let (source, view) = resolve(id, row.timeline.consumer) {
        if view == nil, rows[source]?.timeline.drag == true, drags.bind(id, source) { continue }
        if scrolls.bind(id, source, view, host) { continue }
      }
      host.fades.seek(id, nil, host)
    }
    scrolls.sample(host)
  }
}

extension MacFades {
  fileprivate func seek(
    _ id: UInt32, _ progress: [Double]?, _ host: SessionView, byFinger: Bool = false
  ) {
    guard var state = states[id], let layer = state.layer else { return }
    defer { move(id, host) }
    guard let progress else {
      if state.clocks.isEmpty { return }
      state.clear(keepingReturn: true)
      states[id]?.clocks = []
      states[id]?.faded = false
      return
    }
    if state.basis.reduced && !byFinger {
      if !state.clocks.isEmpty { return }
      state.clocks = state.enter.map { _ in (0, nil) }
    } else {
      let times = state.enter.enumerated().map { i, spec in
        spec.timelineTime(progress[i % progress.count])
      }
      if state.clocks.map(\.pause) == times { return }
      // Held tracks leave the layer's placement and opacity available as
      // the resting values for implicit stops and for the next revision.
      state.clocks = times.map { (0, $0) }
    }
    state.clear(keepingReturn: true)
    // The last animation in effect on a property shows.
    var channels = Channels(state.enter) { i in
      let spec = state.enter[i]
      guard let time = state.clocks[i].pause else { return spec.fillsAfter }
      return Self.directedProgress(spec, atLocalTime: time, earliest: -.infinity) != nil
    }
    state.moves = channels.translate ?? state.moves
    channels.translate = nil
    state.faded =
      channels.opacity.flatMap { i in
        sample(state, i, 0, Double(layer.opacity)) { $0.opacity.map(Double.init) }
      } == 0
    states[id] = state
    var basis = state.basis
    // Compose the turn and scale with a resting list in one matrix. A track with no
    // transform stops holds the list's original functions and pivot.
    if basis.list.active && channels.list == nil {
      channels.list = channels.rotate ?? channels.scale
    }
    if channels.list != nil {
      if let i = channels.rotate {
        let angle = sample(state, i, 0, Double(basis.angle)) { $0.rotate.map(Double.init) }
        basis.angle = Float(angle ?? Double(basis.angle))
      }
      if let i = channels.scale {
        let (x, y) = (Double(basis.scale), Double(basis.scaleY ?? basis.scale))
        basis.scaleY = sample(state, i, 0, y) { $0.scale.map { Double($0.y) } }.map(Float.init)
        basis.scale = Float(sample(state, i, 0, x) { $0.scale.map { Double($0.x) } } ?? x)
      }
      (channels.rotate, channels.scale) = (nil, nil)
    }
    play(
      state.enter, layer, basis, 0, fill: state.fill, clocks: state.clocks, channels: channels)
  }
}
