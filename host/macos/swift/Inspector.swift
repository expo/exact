import AppKit

@MainActor
private final class MacInspector {
  private var size: CGSize?
  private var workspace: NSSplitViewController?
  private var detail: NSViewController?
  private var split: NSViewController? { workspace ?? detail }
  private var panes: [AppRoutePane] = []
  private var sources: [UInt32] = []
  private var observations: [NSKeyValueObservation] = []
  private weak var host: SessionView?
  private(set) var measuring = false

  // AppKit keeps a text view's selection and marked text across windows.
  // A single-line field borrows a different editor in the destination.
  static func move(_ page: NSView, to parent: NSView, id: UInt32, in scene: Snapshot) {
    if page.superview === parent { return }
    let sheet = (page.window as? MacRouteSheet) ?? (parent.window as? MacRouteSheet)
    guard let from = page.window, let to = parent.window,
      let responder = from.firstResponder as? NSView, responder.isDescendant(of: page),
      from === to || scene.entries.contains(where: { $0.node == id && $0.visit == sheet?.visit })
    else {
      parent.addSubview(page)
      return
    }
    let editor = responder as? NSTextView
    let field = editor?.isFieldEditor == true ? editor?.delegate as? NSTextField : nil
    let selection = field == nil ? nil : editor?.selectedRange()
    let target = (field as NSView?) ?? responder
    parent.addSubview(page)
    if to.firstResponder === responder { return }
    guard target.window === to, !target.isHiddenOrHasHiddenAncestor,
      to.makeFirstResponder(target)
    else { return }
    sheet?.previous = nil
    if let selection, let current = field?.currentEditor() as? NSTextView,
      NSMaxRange(selection) <= current.string.utf16.count
    {
      current.setSelectedRange(selection)
    }
  }

  private struct Column {
    let owner: ExactContentOwnerId
    let route: UInt32
    let inspector: Bool
  }

  private var container: UInt32?
  private var hasInspector = false

  private func attachment(_ host: SessionView, _ scene: Snapshot, _ id: UInt32) -> (NSView, CGRect) {
    if let parent = host.views[id] { return (parent, parent.bounds) }
    let (ancestor, frame, origin, grid) = host.placement(id, in: scene)
    return (ancestor, grid.snapRect(frame, origin: origin, in: ancestor))
  }

  func resized(_ host: SessionView) -> Bool {
    if let size, size != host.bounds.size { return true }
    guard let split, let session = host.session else { return false }
    if let container {
      guard let scene = host.snapshot else { return true }
      let (parent, frame) = attachment(host, scene, container)
      return parent !== split.view.superview || frame != split.view.frame
    }
    let row = macInspectorColumn(session)
    return !row.visible || split.view.frame.minX != CGFloat(row.x_px)
      || split.view.frame.width != CGFloat(row.width_px)
  }

  func reconcile(_ host: SessionView, _ snapshot: Snapshot, changed: Bool) -> Bool {
    guard changed || resized(host), let session = host.session, let window = host.window else {
      return false
    }
    let entries = snapshot.entries
    let sidebar = host.routeRoots.mountedSidebar
    // Entry order is local to each stack. A new detail can precede its source.
    let base = entries.filter {
      $0.modal_group == 0 && $0.column < 3 && host.routeRoots.visible.contains($0.node)
    }.sorted {
      $0.column == $1.column ? $0.node == sidebar && $1.node != sidebar : $0.column < $1.column
    }
    guard let detail = base.last else {
      retire()
      return false
    }
    let info = entries.first {
      $0.outlet == detail.outlet && $0.presentation == ScenePresentation.inspector.rawValue
    }
    func owner(_ entry: ExactSceneEntry) -> ExactContentOwnerId? {
      snapshot.node(entry.node).map { ExactContentOwnerId(node: entry.node, generation: $0.generation) }
    }
    var columns: [Column] = []
    // A folded source and its successor share a logical column. Retain both
    // native panes so the split can slide back without reparenting the editor.
    let folded = base.count > 1 && base[0].node == sidebar && base[0].column == base[1].column
    for entry in base where entry.outlet == detail.outlet {
      guard let id = owner(entry) else {
        retire()
        return false
      }
      let source = entries.last {
        $0.outlet == entry.outlet && $0.column == entry.column && $0.modal_group == 0
          && (!folded || ($0.node == sidebar) == (entry.node == sidebar))
          && macColumnWidths[$0.route] != nil
          && entryPresentedStack($0) == entryPresentedStack(entry)
      }
      columns.append(Column(owner: id, route: source?.route ?? entry.route, inspector: false))
    }
    let bounded = columns.dropLast().contains { macColumnWidths[$0.route] != nil }
    let row = macInspectorColumn(session)
    var frame = CGRect(
      x: CGFloat(row.x_px), y: 0, width: CGFloat(row.width_px), height: host.bounds.height)
    var parent: NSView = host
    var root: UInt32?
    if bounded {
      // The entries’ containing block stays in document coordinates after attachment.
      guard let block = UInt32(exactly: snapshot.parent(detail.node)), snapshot.node(block) != nil
      else {
        retire()
        return false
      }
      (parent, frame) = attachment(host, snapshot, block)
      root = block
    } else {
      columns = Array(columns.suffix(1))
    }
    let panel = info.flatMap(owner)
    if row.visible && row.column == detail.column, let info, let panel {
      columns.append(Column(owner: panel, route: info.route, inspector: true))
    }
    let inspecting = columns.last?.inspector == true
    let layouts = columns.dropLast().map(\.route)
    if container != root || hasInspector != inspecting || sources != layouts
      || columns.count != panes.count
      || split?.view.window !== window
      || zip(panes, columns).contains(where: {
        $1.inspector && !$0.belongs(to: window, owner: $1.owner)
      })
    {
      retire(
        keepingWorkspace: bounded && container == root && sources.first == layouts.first
          && workspace?.view.window === window)
    }
    for (pane, column) in zip(panes, columns) where !pane.belongs(to: window, owner: column.owner) {
      if let old = pane.splitOwner, host.detachRoute(old, from: pane) {
        host.reportRoute(old, content: nil)
      }
      pane.originalMask = nil
      pane.splitOwner = column.owner
    }
    let mounted =
      columns.count > 1
      && layout(host, parent, columns, frame, bounded: bounded, folded: folded)
    if mounted {
      let tab = entryPresentedStack(detail)
      let rootSplit = bounded && (tab == 0 || tab == columns[0].route)
      host.routeRoots.mountedSidebar = rootSplit ? columns[0].owner.node : nil
      container = root
      sources = layouts
      hasInspector = inspecting
      // Dock the document panes before the inspector handshake yields a frame.
      for pane in panes {
        if pane === panes.last && inspecting && host.routeSheets.front != nil { continue }
        if let id = pane.splitOwner, host.routeOwners.pane(id.node, id.generation) !== pane {
          _ = host.attachRoute(id, to: pane)
        }
      }
    } else {
      retire()
    }
    size = host.bounds.size
    let attach = mounted && inspecting
    if let info, let panel, attach != (info.column == 3) {
      let result = exact_session_attach_inspector(session, info.visit, panel, attach)
      if result > 0 { return true }
      if result == -2 {
        host.routeSheets.retryAttachment()
        return false
      }
      retire()
      return false
    }
    sample()
    return false
  }

  private func layout(
    _ host: SessionView, _ parent: NSView, _ columns: [Column], _ frame: CGRect,
    bounded: Bool, folded: Bool
  ) -> Bool {
    guard frame.width > 0 && frame.height > 0 else { return false }
    self.host = host
    // Keep the native sidebar and divider mounted as detail columns come and go.
    if bounded && workspace == nil {
      workspace =
        makeColumns(columns.prefix(2), frame: frame, sidebar: true) as? NSSplitViewController
    } else if !bounded && detail == nil {
      detail = makeColumns(columns[...], frame: frame, sidebar: false)
    }
    guard let split else { return false }
    if split.view.superview !== parent {
      // AppKit needs the Exact-owned frames to constrain native divider travel.
      var ancestor: NSView? = parent
      while let view = ancestor, view !== host {
        if let box = view as? SceneBoxView { box.translatesAutoresizingMaskIntoConstraints = true }
        ancestor = view.superview
      }
      split.view.translatesAutoresizingMaskIntoConstraints = true
      let sibling = columns.compactMap { host.views[$0.owner.node] }.first {
        $0.superview === parent
      }
      parent.addSubview(split.view, positioned: .below, relativeTo: sibling)
    }
    if split.view.frame != frame { split.view.frame = frame }
    if let item = workspace?.splitViewItems.first, item.isCollapsed != folded {
      if size == host.bounds.size, host.routeRoots.mountedSidebar == columns[0].owner.node,
        !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
      {
        item.animator().isCollapsed = folded
      } else {
        item.isCollapsed = folded
      }
    }
    split.view.layoutSubtreeIfNeeded()
    if detail == nil, let slot = workspace?.splitViewItems.last?.viewController {
      let child = makeColumns(columns.dropFirst(), frame: slot.view.bounds, sidebar: false)
      slot.addChild(child)
      child.view.translatesAutoresizingMaskIntoConstraints = false
      slot.view.addSubview(child.view)
      NSLayoutConstraint.activate([
        child.view.leadingAnchor.constraint(equalTo: slot.view.leadingAnchor),
        child.view.trailingAnchor.constraint(equalTo: slot.view.trailingAnchor),
        child.view.topAnchor.constraint(equalTo: slot.view.topAnchor),
        child.view.bottomAnchor.constraint(equalTo: slot.view.bottomAnchor),
      ])
      child.view.layoutSubtreeIfNeeded()
      detail = child
    }
    return panes.dropFirst(folded ? 1 : 0).allSatisfy { !$0.isHidden && $0.bounds.width > 0 }
  }

  private func makeColumns(_ columns: ArraySlice<Column>, frame: CGRect, sidebar: Bool)
    -> NSViewController
  {
    func hasDetail(_ index: Int) -> Bool {
      index + 1 < columns.endIndex && !columns[index + 1].inspector
    }
    func page(_ index: Int, _ frame: CGRect, in split: NSSplitView?) -> AppRoutePane {
      let column = columns[index]
      let pane = AppRoutePane(frame: frame)
      pane.anchorsTrailing = !hasDetail(index)
      pane.clipsToBounds = true
      pane.splitOwner = column.owner
      pane.split = split
      panes.append(pane)
      observations.append(pane.observe(\.safeAreaInsets) { view, _ in view.needsLayout = true })
      pane.onLayout = { [weak self] in
        guard let self, self.host?.routeSheets.transitioning == false else { return }
        self.measure()
      }
      return pane
    }
    if columns.count == 1 {
      let child = NSViewController()
      child.view = page(columns.startIndex, frame, in: workspace?.splitView)
      return child
    }
    let controller = NSSplitViewController()
    controller.splitView.isVertical = true
    controller.splitView.dividerStyle = .thin
    controller.view.frame = frame
    let divider = controller.splitView.dividerThickness
    var remaining = controller.view.bounds
    for index in columns.indices {
      let column = columns[index]
      let first = index == columns.startIndex
      let spec = hasDetail(index) ? macColumnWidths[column.route] : nil
      let width =
        spec.map { min($0.width, max($0.min, remaining.width - $0.min - divider)) }
        ?? remaining.width / CGFloat(columns.endIndex - index)
      let slice = remaining.divided(atDistance: width, from: .minXEdge).slice
      remaining = remaining.divided(atDistance: width + divider, from: .minXEdge).remainder
      let child = NSViewController()
      child.view =
        sidebar && !first ? NSView(frame: slice) : page(index, slice, in: controller.splitView)
      let item: NSSplitViewItem
      if sidebar && first {
        item = NSSplitViewItem(sidebarWithViewController: child)
        item.collapseBehavior = .preferResizingSiblingsWithFixedSplitView
      } else if column.inspector {
        item = NSSplitViewItem(inspectorWithViewController: child)
      } else {
        item = NSSplitViewItem(viewController: child)
      }
      if let spec {
        // The sidebar yields to a drag (490). The room yields to the thread (250).
        item.holdingPriority = .init(sidebar ? 252 : 249)
        item.minimumThickness = spec.min
        item.maximumThickness = spec.max
        item.automaticMaximumThickness = spec.width
        item.preferredThicknessFraction = min(1, spec.width / max(1, frame.width))
      } else if !first, !column.inspector, let source = macColumnWidths[columns[index - 1].route] {
        item.minimumThickness = min(width, source.min)
      }
      item.canCollapse = false
      controller.addSplitViewItem(item)
    }
    if sidebar || workspace != nil {
      let key = columns.dropLast().map { "\($0.route)-\(macColumnWidths[$0.route]?.width ?? 0)" }
      controller.splitView.autosaveName = .init("Exact.panes." + key.joined(separator: "."))
    }
    return controller
  }

  func measure() {
    guard !measuring, split != nil else { return }
    measuring = true
    DispatchQueue.main.async { [weak self] in
      guard let self else { return }
      self.measuring = false
      self.sample()
    }
  }

  private func sample() {
    guard let host, !host.retired else { return }
    for pane in panes {
      guard let id = pane.splitOwner,
        host.routeOwners.pane(id.node, id.generation) === pane
      else { continue }
      host.reportRoute(id, content: pane)
    }
  }

  func retire(keepingWorkspace: Bool = false) {
    let keep = keepingWorkspace ? 1 : 0
    if hasInspector, let host, let pane = panes.last, let panel = pane.splitOwner,
      host.routeOwners.pane(panel.node, panel.generation) === pane
    {
      saveMacInspectorReader(host, panel)
    }
    for pane in panes.dropFirst(keep) {
      pane.onLayout = nil
      if let host, let id = pane.splitOwner, host.detachRoute(id, from: pane) {
        host.reportRoute(id, content: nil)
      }
    }
    panes.removeSubrange(keep...)
    observations.removeSubrange(keep...)
    sources.removeSubrange(keep...)
    hasInspector = false
    detail?.view.removeFromSuperview()
    detail?.removeFromParent()
    detail = nil
    if keepingWorkspace { return }
    host?.routeRoots.mountedSidebar = nil
    container = nil
    workspace?.view.removeFromSuperview()
    workspace = nil
    size = nil
    host = nil
  }
}
