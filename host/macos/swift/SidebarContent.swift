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

  func sync(_ host: SessionView, _ scene: Snapshot, _ bar: UInt32?) {
    self.host = host
    var remaining = panes
    if let bar, let parent = UInt32(exactly: scene.parent(bar)) {
      for column in scene.children(parent) where column != bar {
        for node in scene.children(column) {
          guard let item: ExactSceneTabBarItem = scene.row(node, .tabbaritem), item.bar == bar,
            let slot = SidebarSlot(rawValue: item.flags), let root = scene.node(node),
            let view = host.views[node]
          else { continue }
          let id = ExactContentOwnerId(node: node, generation: root.generation)
          let pane = panes[slot] ?? AppRoutePane()
          remaining[slot] = nil
          if pane.superview == nil {
            let parent: NSView = slot == .bottom ? self : document
            parent.addSubview(pane)
            panes[slot] = pane
          }
          if host.routeOwners.pane(node, root.generation) !== pane {
            if let old = pane.splitOwner { releasePane(old, host) }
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
    for (slot, pane) in remaining {
      if let id = pane.splitOwner { releasePane(id, host) }
      pane.removeFromSuperview()
      panes[slot] = nil
    }
    needsLayout = true
  }

  private func releasePane(_ id: ExactContentOwnerId, _ host: SessionView) {
    host.routeOwners.mounts[id.node] = nil
    host.routeOwners.stopMeasuring(id)
    DispatchQueue.main.async { [weak host] in
      guard let host, host.routeOwners.pane(id.node, id.generation) == nil else { return }
      host.reportRoute(id, content: nil)
    }
  }

  func resize(_ scene: Snapshot) {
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

@MainActor func sidebarContainer(_ scroll: NSScrollView, _ list: MacTabList) -> NSView {
  SidebarContent(scroll, list)
}

@MainActor func mountSidebarContent(
  _ edge: NSSplitViewItem, _ host: SessionView, _ scene: Snapshot, _ bar: UInt32?
) {
  guard let content = edge.viewController.view as? SidebarContent else { return }
  content.sync(host, scene, bar)
  updateSidebarVisibility(host)
}

@MainActor func resizeSidebarContent(_ host: SessionView, _ scene: Snapshot) {
  guard let sidebar = host.window?.contentViewController as? MacTabSidebar,
    let content = sidebar.splitViewItems.first?.viewController.view as? SidebarContent
  else { return }
  content.resize(scene)
}

@MainActor func updateSidebarVisibility(_ host: SessionView) {
  guard let sidebar = host.window?.contentViewController as? MacTabSidebar,
    let edge = sidebar.splitViewItems.first,
    let content = edge.viewController.view as? SidebarContent
  else { return }
  if edge.isCollapsed, let responder = host.window?.firstResponder as? NSView,
    responder.isDescendant(of: content)
  {
    host.window?.makeFirstResponder(nil)
  }
  content.subviews.forEach { $0.isHidden = edge.isCollapsed }
}
