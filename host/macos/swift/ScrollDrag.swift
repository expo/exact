import AppKit

// AppKit can track a gesture itself after the first event reaches the scroll view.
@MainActor func monitorMacScrollDrag(_ host: SessionView, _ event: NSEvent) -> Bool {
  guard event.type == .scrollWheel else { return false }
  if let view = (host.scrollReportsStorage as? MacScrollReports)?.drag.owner,
    event.window === view.window,
    event.phase == .ended || event.phase == .cancelled || !event.momentumPhase.isEmpty
  {
    MacScrollDrag.wheel(view, event)
  }
  return true
}

/// One scroll view owns the direct input. AppKit keeps live scrolling through momentum.
final class MacScrollDrag {
  fileprivate weak var owner: SceneScrollView?
  private var generation: UInt32?
  private var released = false

  @MainActor static func wheel(_ view: SceneScrollView, _ event: NSEvent) {
    guard let drag = view.host?.scrollReports.drag else { return }
    if !event.momentumPhase.isEmpty {
      finish(view, momentum: true)
    } else if event.phase == .cancelled {
      finish(view, cancelled: true)
    } else if event.phase == .ended {
      // A separate momentum event can follow the finger lift.
      if drag.owner === view { drag.released = true }
    } else if event.phase != .mayBegin {
      if drag.released || event.phase == .began { finish(view) }
      arm(view)
    }
  }

  @MainActor static func arm(_ view: SceneScrollView) {
    guard let host = view.host, let scene = host.snapshot,
      let row: ExactSceneScrollExtent = scene.row(view.nodeId, .scrollextent),
      row.drag_start != 0
    else { return }
    let drag = host.scrollReports.drag
    if drag.owner === view { return }
    if let previous = drag.owner { finish(previous) }
    drag.owner = view
    drag.generation = nil
    drag.released = false
  }

  @discardableResult @MainActor static func moved(_ view: SceneScrollView) -> Bool {
    guard let host = view.host, let session = host.session, let scene = host.snapshot,
      let generation = view.nodeGeneration, host.views[view.nodeId] === view
    else { return false }
    let drag = host.scrollReports.drag
    guard drag.owner === view, drag.generation == nil else { return false }
    let target = ExactSceneTarget(
      revision: scene.header.revision, node: view.nodeId, generation: generation)
    drag.generation = generation
    if postAppNativeEvent(session, target, SceneNativeEvent.scrolldragstart.rawValue, "", scene) {
      host.take()
      return true
    } else {
      drag.generation = nil
      return false
    }
  }

  @MainActor static func finish(
    _ view: SceneScrollView, momentum: Bool = false, cancelled: Bool = false
  ) {
    guard let host = view.host, let drag = (host.scrollReportsStorage as? MacScrollReports)?.drag,
      drag.owner === view
    else { return }
    drag.owner = nil
    guard let generation = drag.generation, generation == view.nodeGeneration,
      host.views[view.nodeId] === view, let session = host.session
    else { return }
    // A single wheel tick can begin and end before the run loop posts its offset.
    if host.scrollReports.pending[view.nodeId] != nil { host.flushMacScrollReports() }
    guard let scene = host.snapshot, host.views[view.nodeId] === view,
      view.nodeGeneration == generation
    else { return }
    let position = view.contentView.scrollPosition
    let stop =
      cancelled || view.snapAxis == 0
      ? position : snapMacScrollTarget(host, view.nodeId, view, position)
    let snaps =
      max(abs(stop.x - position.x), abs(stop.y - position.y)) > view.contentView.scrollPixel / 2
    let target = ExactSceneTarget(
      revision: scene.header.revision, node: view.nodeId, generation: generation)
    let value = "0,0,\(stop.x),\(stop.y),\(momentum || snaps ? 1 : 0)"
    if postAppNativeEvent(session, target, SceneNativeEvent.scrolldragend.rawValue, value, scene) {
      host.take()
    }
  }
}
