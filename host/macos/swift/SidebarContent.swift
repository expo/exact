import AppKit

private enum SidebarSlot: UInt32 {
  case header = 1024
  case footer = 2048
  case bottom = 4096
}

// A layout-only root still needs a view to carry its descendants out of the page.
func macSidebarRoot(_ scene: Snapshot, _ node: UInt32) -> Bool {
  guard let item: ExactSceneTabBarItem = scene.row(node, .tabbaritem) else { return false }
  return SidebarSlot(rawValue: item.flags) != nil
}

private final class SidebarDocument: NSView {
  override var isFlipped: Bool { true }
}

/// The outline and its two neighbours share one clip view. The toolbar takes
/// space out of the scroll view, so even the final line can scroll into view.
private final class SidebarContent: NSView {
  override var isFlipped: Bool { true }
  private let document = SidebarDocument()
  private let scroll: NSScrollView
  private let list: NSOutlineView
  private var panes: [SidebarSlot: AppRoutePane] = [:]
  private var duplicates: [UInt32: UInt32] = [:]
  private weak var host: SessionView?

  init(_ scroll: NSScrollView, _ list: NSOutlineView) {
    self.scroll = scroll
    self.list = list
    super.init(frame: scroll.frame)
    addSubview(scroll)
    scroll.documentView = document
    document.addSubview(list)
  }

  required init?(coder: NSCoder) { nil }

  func pane(at point: NSPoint) -> NSView? {
    panes.values.first {
      !$0.isHiddenOrHasHiddenAncestor
        && $0.visibleContentBounds.contains($0.convert(point, from: nil))
    }
  }

  override func rightMouseDown(with event: NSEvent) {
    if let host, host.pointerRoot === host, pane(at: event.locationInWindow) != nil {
      host.rightMouseDown(with: event)
    } else {
      super.rightMouseDown(with: event)
    }
  }

  func sync(_ host: SessionView, _ scene: Snapshot, _ bar: UInt32?) {
    self.host = host
    let previous = duplicates
    duplicates.removeAll()
    var next: [SidebarSlot: AppRoutePane] = [:]
    if let bar, let parent = UInt32(exactly: scene.parent(bar)) {
      for column in scene.children(parent) where column != bar {
        for node in scene.children(column) {
          guard let item: ExactSceneTabBarItem = scene.row(node, .tabbaritem), item.bar == bar,
            let slot = SidebarSlot(rawValue: item.flags), let root = scene.node(node),
            let view = host.views[node]
          else { continue }
          let id = ExactContentOwnerId(node: node, generation: root.generation)
          guard next[slot] == nil else {
            duplicates[node] = id.generation
            view.removeFromSuperview()
            continue
          }
          let pane = panes[slot] ?? AppRoutePane()
          next[slot] = pane
          if pane.superview == nil {
            let parent: NSView = slot == .bottom ? self : document
            parent.addSubview(pane)
            host.trackPointer(in: pane, activity: .activeInKeyWindow)
          }
          if host.routeOwners.pane(node, root.generation) !== pane {
            releasePane(pane, host, scene)
            pane.splitOwner = id
            host.routeOwners.mount(pane, for: id)
            pane.onLayout = { [weak host, weak pane] in
              DispatchQueue.main.async { [weak host, weak pane] in
                guard let host, let pane, host.routeOwners.pane(node, id.generation) === pane
                else { return }
                host.reportRoute(id, content: pane)
              }
            }
          }
          if view.superview !== pane {
            pane.addSubview(view)
            host.place(node, in: scene)
            host.keyViewLoopDirty = true
          }
        }
      }
    }
    for (slot, pane) in panes where next[slot] == nil {
      releasePane(pane, host, scene)
      pane.removeFromSuperview()
    }
    for (node, generation) in previous where duplicates[node] == nil {
      if scene.node(node)?.generation == generation, host.views[node]?.superview == nil {
        restore(node, host, scene)
      }
    }
    panes = next
    needsLayout = true
  }

  private func restore(_ node: UInt32, _ host: SessionView, _ scene: Snapshot) {
    guard let view = host.views[node] else { return }
    host.placement(node, in: scene).parent.addSubview(view)
    host.place(node, in: scene)
  }

  private func releasePane(_ pane: AppRoutePane, _ host: SessionView, _ scene: Snapshot) {
    guard let id = pane.splitOwner else { return }
    pane.splitOwner = nil
    pane.onLayout = nil
    if host.routeOwners.pane(id.node, id.generation) === pane {
      host.routeOwners.mounts[id.node] = nil
    }
    if let view = host.views[id.node], view.superview === pane, scene.node(id.node) != nil {
      restore(id.node, host, scene)
    }
    for view in pane.subviews { view.removeFromSuperview() }
    host.routeOwners.stopMeasuring(id)
    DispatchQueue.main.async { [weak host] in
      guard let host, host.routeOwners.pane(id.node, id.generation) == nil else { return }
      host.reportRoute(id, content: nil)
    }
  }

  func resize(_ scene: Snapshot) {
    // An ordinary page placement can reattach a skipped root between tab revisions.
    for (node, generation) in duplicates where scene.node(node)?.generation == generation {
      host?.views[node]?.removeFromSuperview()
    }
    for pane in panes.values {
      if let id = pane.splitOwner, let node = scene.node(id.node),
        pane.frame.height != max(1, ceil(CGFloat(node.height)))
      {
        needsLayout = true
        break
      }
    }
  }

  override func layout() {
    super.layout()
    guard bounds.width > 0, bounds.height > 0 else { return }
    func height(_ slot: SidebarSlot) -> CGFloat {
      guard let id = panes[slot]?.splitOwner, let root = host?.snapshot?.node(id.node)
      else { return 0 }
      return max(1, ceil(CGFloat(root.height)))
    }
    let bottom = height(.bottom)
    scroll.frame = NSRect(x: 0, y: 0, width: bounds.width, height: max(0, bounds.height - bottom))
    panes[.bottom]?.frame = NSRect(x: 0, y: scroll.frame.maxY, width: bounds.width, height: bottom)
    let width = scroll.contentSize.width
    let top = height(.header)
    let rows = list.numberOfRows == 0 ? 0 : list.rect(ofRow: list.numberOfRows - 1).maxY
    let foot = height(.footer)
    document.frame = NSRect(x: 0, y: 0, width: width, height: top + rows + foot)
    panes[.header]?.frame = NSRect(x: 0, y: 0, width: width, height: top)
    list.frame = NSRect(x: 0, y: top, width: width, height: rows)
    panes[.footer]?.frame = NSRect(x: 0, y: top + rows, width: width, height: foot)
  }
}

@MainActor private func sidebarContent(_ edge: NSSplitViewItem) -> SidebarContent? {
  let root: NSView = edge.viewController.view
  return root as? SidebarContent ?? root.subviews.first as? SidebarContent
}

@MainActor func sidebarHitRoot(_ host: SessionView, _ point: NSPoint) -> NSView? {
  guard let sidebar = host.window?.contentViewController as? MacTabSidebar,
    let edge = sidebar.splitViewItems.first, !edge.isCollapsed,
    let content = sidebarContent(edge)
  else { return nil }
  return content.pane(at: point)
}

@MainActor func resizeSidebarDocument(_ list: MacTabList) {
  list.enclosingScrollView?.superview?.needsLayout = true
}

@MainActor func sidebarContainer(_ scroll: NSScrollView, _ list: MacTabList) -> NSView {
  SidebarContent(scroll, list)
}

@MainActor func mountSidebarContent(
  _ edge: NSSplitViewItem, _ host: SessionView, _ scene: Snapshot, _ bar: UInt32?
) {
  guard let content = sidebarContent(edge) else { return }
  content.sync(host, scene, bar)
  updateSidebarVisibility(host)
}

@MainActor func resizeSidebarContent(_ host: SessionView, _ scene: Snapshot) {
  guard let sidebar = host.window?.contentViewController as? MacTabSidebar,
    let edge = sidebar.splitViewItems.first, let content = sidebarContent(edge)
  else { return }
  content.resize(scene)
}

@MainActor func updateSidebarVisibility(_ host: SessionView) {
  guard let sidebar = host.window?.contentViewController as? MacTabSidebar,
    let edge = sidebar.splitViewItems.first,
    let content = sidebarContent(edge)
  else { return }
  if edge.isCollapsed, let responder = host.window?.firstResponder as? NSView,
    responder.isDescendant(of: content)
  {
    host.window?.makeFirstResponder(nil)
  }
  content.subviews.forEach { $0.isHidden = edge.isCollapsed }
}
