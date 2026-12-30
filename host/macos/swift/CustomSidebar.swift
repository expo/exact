import AppKit

private let customSidebarFlag: UInt32 = 8192

private final class CustomSidebarEdge: NSView {
  var custom: MacCustomSidebarHost?
  weak var host: SessionView?

  // The pane is beside the page, so a click that no control takes does not reach the page.
  override func rightMouseDown(with event: NSEvent) {
    if let host, host.pointerRoot === host, let pane = custom?.pane,
      pane.visibleContentBounds.contains(pane.convert(event.locationInWindow, from: nil))
    {
      host.rightMouseDown(with: event)
    } else {
      super.rightMouseDown(with: event)
    }
  }
}

@MainActor func customSidebarContainer(_ tabs: NSView) -> NSView {
  let edge = CustomSidebarEdge(frame: tabs.frame)
  tabs.autoresizingMask = [.width, .height]
  edge.addSubview(tabs)
  return edge
}

@MainActor
private final class MacCustomSidebarHost {
  let owner: ExactContentOwnerId
  let pane: AppRoutePane
  var safeObservation: NSKeyValueObservation?
  var trackingArea: NSTrackingArea?
  var queued = false

  init(owner: ExactContentOwnerId, pane: AppRoutePane) {
    self.owner = owner
    self.pane = pane
  }
}

@MainActor private func placeCustomSubtree(
  _ host: SessionView, _ id: UInt32, in snapshot: Snapshot
) {
  if let view = host.views[id] {
    let parent = host.placement(id, in: snapshot).parent
    if view.superview !== parent { parent.addSubview(view) }
    host.place(id, in: snapshot)
    host.resnapDescendants(id, in: snapshot)
    return
  }
  snapshot.withChildren(id) { children in
    for child in children { placeCustomSubtree(host, child, in: snapshot) }
  }
}

@MainActor private func retireCustomSidebar(_ sidebar: MacTabSidebar, _ snapshot: Snapshot) {
  guard let edge = sidebar.edgeContainer as? CustomSidebarEdge, let held = edge.custom else {
    return
  }
  edge.custom = nil
  edge.subviews.first?.isHidden = false
  held.safeObservation?.invalidate()
  if let area = held.trackingArea { held.pane.removeTrackingArea(area) }
  held.pane.onLayout = nil
  let host = sidebar.host
  let id = held.owner
  if host.routeOwners.pane(id.node, id.generation) === held.pane {
    host.routeOwners.mounts[id.node] = nil
    host.routeOwners.stopMeasuring(id)
  }
  if snapshot.node(id.node)?.generation == id.generation {
    placeCustomSubtree(host, id.node, in: snapshot)
  }
  held.pane.removeFromSuperview()
  host.keyViewLoopDirty = true
  DispatchQueue.main.async { [weak host] in
    guard let host, !host.retired, host.routeOwners.pane(id.node, id.generation) == nil else {
      return
    }
    if let snapshot = host.snapshot { host.routeOwners.retainMounted(snapshot) }
    host.reportRoute(id, content: nil)
  }
}

@MainActor func macSyncCustomSidebar(_ sidebar: MacTabSidebar, _ snapshot: Snapshot) -> Bool {
  guard let edge = sidebar.edgeContainer as? CustomSidebarEdge else { return false }
  var found: ExactContentOwnerId?
  if !sidebar.hasTabs {
    for id in snapshot.all {
      guard let item: ExactSceneTabBarItem = snapshot.row(id, .tabbaritem), item.bar == 0,
        item.flags == customSidebarFlag, let node = snapshot.node(id)
      else { continue }
      found = ExactContentOwnerId(node: id, generation: node.generation)
      break
    }
  }
  guard let owner = found else {
    retireCustomSidebar(sidebar, snapshot)
    return false
  }
  if let held = edge.custom,
    held.owner.node == owner.node, held.owner.generation == owner.generation
  {
    edge.subviews.first?.isHidden = true
    placeCustomSubtree(sidebar.host, owner.node, in: snapshot)
    return true
  }
  retireCustomSidebar(sidebar, snapshot)
  let host = sidebar.host
  let pane = AppRoutePane(frame: edge.bounds)
  pane.autoresizingMask = [.width, .height]
  pane.respectsSafeArea = true
  pane.splitOwner = owner
  pane.split = sidebar.splitView
  edge.subviews.first?.isHidden = true
  edge.addSubview(pane)
  host.routeOwners.mount(pane, for: owner)
  let held = MacCustomSidebarHost(owner: owner, pane: pane)
  held.trackingArea = host.trackPointer(in: pane, activity: .activeInKeyWindow)
  held.safeObservation = pane.observe(\.safeAreaInsets) { view, _ in view.needsLayout = true }
  pane.onLayout = { [weak host, weak held] in
    guard let held, !held.queued else { return }
    held.queued = true
    DispatchQueue.main.async { [weak host, weak held] in
      guard let held else { return }
      held.queued = false
      guard let host, !host.retired,
        host.routeOwners.pane(owner.node, owner.generation) === held.pane
      else { return }
      if host.reportRoute(owner, content: held.pane), let scene = host.snapshot {
        placeCustomSubtree(host, owner.node, in: scene)
      }
    }
  }
  edge.custom = held
  edge.host = host
  host.keyViewLoopDirty = true
  placeCustomSubtree(host, owner.node, in: snapshot)
  pane.onLayout?()
  return true
}

@MainActor func macCustomSidebarPane(_ host: SessionView) -> NSView? {
  guard let sidebar = host.window?.contentViewController as? MacTabSidebar,
    !sidebar.splitViewItems[0].isCollapsed,
    let held = (sidebar.edgeContainer as? CustomSidebarEdge)?.custom
  else { return nil }
  return held.pane
}
