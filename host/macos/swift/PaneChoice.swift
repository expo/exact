import AppKit

@inline(__always) func macPaneHidden(_ entry: ExactSceneEntry) -> Bool { entry.paneHidden }

/// The page that takes the focus of a pane that hides, if the focus was in it.
func macPaneSuccessor(
  _ entries: [ExactSceneEntry], _ visible: Set<UInt32>, _ focused: (UInt32) -> Bool
) -> UInt32? {
  guard let pane = entries.first(where: { $0.paneHidden && focused($0.node) }) else { return nil }
  return entries.first { $0.outlet == pane.outlet && visible.contains($0.node) }?.node
}

/// A page as its own target takes the focus at its first stop, or else in the window's content.
@MainActor func enterMacPage(_ host: SessionView, _ page: UInt32, _ target: UInt32) -> Bool {
  guard page == target, let scene = host.snapshot, let root = host.views[page],
    let owner = root.window
  else { return false }
  let stop = host.contentStop(beside: page, in: scene, owner, forward: true)
  if let stop, stop.isDescendant(of: root), owner.makeFirstResponder(stop) { return true }
  host.restoreRootResponder()
  return true
}

/// The split toolbar and any choices still waiting for room in the worker queue.
@MainActor final class AppPaneChoice {
  fileprivate var header: RouteHeader?
  private var waiting: [UInt32: Bool] = [:]
  private var previousTitle: String?

  func pageTitle(_ host: SessionView, _ scene: Snapshot) -> String? {
    if let entry = scene.entries.last(where: {
      $0.modal_group == 0 && host.routeRoots.toolbarRoutes.contains($0.node)
    }) {
      let title = scene.sideText(entry.node, .chrome)
      if !title.isEmpty {
        if previousTitle == nil { previousTitle = host.window?.title }
        return title
      }
    }
    defer { previousTitle = nil }
    return previousTitle
  }

  func restore(_ host: SessionView) {
    for (route, split) in macSplits where split.choice {
      if let key = host.splitKey(route), UserDefaults.standard.bool(forKey: key + ".hidden") {
        waiting[route] = true
      }
    }
    _ = send(host)
  }

  /// The scene does not show a waiting choice yet. A second press takes it back.
  func hides(_ pane: ExactSceneEntry) -> Bool { waiting[pane.route] ?? pane.paneHidden }

  func toggle(_ host: SessionView, _ pane: ExactSceneEntry) {
    let hidden = !hides(pane)
    waiting[pane.route] = hidden
    if let key = host.splitKey(pane.route) {
      UserDefaults.standard.set(hidden, forKey: key + ".hidden")
    }
    if send(host) { host.take() }
  }

  func retry(_ host: SessionView) { _ = send(host) }

  private func send(_ host: SessionView) -> Bool {
    guard let session = host.session else { return false }
    var taken = false
    for (route, hidden) in waiting {
      let result = macSetSplitWidth(session, route, hidden ? 0 : .max)
      if result == -2 { break }
      waiting[route] = nil
      taken = taken || result > 0
    }
    return taken
  }
}

// The person hides the first column of the split in the key window, and shows it again.
extension SessionView: NSUserInterfaceValidations {
  private var splitPane: ExactSceneEntry? {
    guard let entries = snapshot?.entries,
      let detail = entries.last(where: {
        $0.modal_group == 0 && $0.column == 1 && routeRoots.visible.contains($0.node)
      })
    else { return nil }
    return entries.last {
      $0.modal_group == 0 && $0.outlet == detail.outlet && $0.column == 0
        && entryPresentedStack($0) == entryPresentedStack(detail)
        && ($0.paneHidden || routeRoots.visible.contains($0.node))
    }
  }

  func syncRouteHeader() {
    guard let page = superview as? MacSidebarPage else { return }
    // A tab sidebar owns the window's single tracking separator while it is present.
    let current = paneChoice.header
    let available = page.tracked == nil || page.tracked === current?.splitView
    guard available, let pane = splitPane, let view = views[pane.node] else {
      if let current {
        if available { page.track(nil) }
        current.view.removeFromSuperview()
        paneChoice.header = nil
      }
      return
    }
    let header = current ?? RouteHeader(page)
    paneChoice.header = header
    let frame = view.convert(view.bounds, to: page)
    let leading =
      page.userInterfaceLayoutDirection == .rightToLeft
      ? page.bounds.maxX - frame.minX : frame.maxX
    header.place(pane.paneHidden ? frame.width : leading, hidden: pane.paneHidden)
    page.track(header.splitView)
  }

  // Tabs in a sidebar keep the command.
  private func tabSidebar(_ item: Any?) -> NSSplitViewController? {
    guard let item = item as? NSValidatedUserInterfaceItem,
      let tabs = window?.contentViewController as? NSSplitViewController,
      tabs.validateUserInterfaceItem(item)
    else { return nil }
    return tabs
  }

  public func validateUserInterfaceItem(_ item: NSValidatedUserInterfaceItem) -> Bool {
    guard item.action == #selector(toggleSidebar) else { return true }
    if tabSidebar(item) != nil { return true }
    let pane = splitPane
    (item as? NSMenuItem)?.title = macMenuTitle(
      pane.map(paneChoice.hides) == true ? "Show Sidebar" : "Hide Sidebar")
    return pane != nil
  }

  @objc func toggleSidebar(_ sender: Any?) {
    if let tabs = tabSidebar(sender) { return tabs.toggleSidebar(sender) }
    if let pane = splitPane { paneChoice.toggle(self, pane) }
  }
}

/// Project just the title bar into a native split. The scene owns both page frames and the
/// draggable divider below it. A toolbar action changes the same choice as the View menu.
@MainActor private final class RouteHeader: NSSplitViewController {
  private let width: NSLayoutConstraint
  private unowned let host: SessionView

  init(_ page: MacSidebarPage) {
    host = page.host
    let (list, detail) = (NSViewController(), NSViewController())
    list.view = NSView()
    detail.view = NSView()
    width = list.view.widthAnchor.constraint(equalToConstant: 0)
    super.init(nibName: nil, bundle: nil)
    let side = NSSplitViewItem(sidebarWithViewController: list)
    addSplitViewItem(side)
    addSplitViewItem(NSSplitViewItem(viewController: detail))
    page.addSubview(view, positioned: .below, relativeTo: host)
    view.translatesAutoresizingMaskIntoConstraints = false
    view.setAccessibilityElement(false)
    NSLayoutConstraint.activate([
      width, view.leadingAnchor.constraint(equalTo: page.leadingAnchor),
      view.trailingAnchor.constraint(equalTo: page.trailingAnchor),
      view.topAnchor.constraint(equalTo: page.topAnchor),
      view.bottomAnchor.constraint(equalTo: page.safeAreaLayoutGuide.topAnchor),
    ])
  }

  required init?(coder: NSCoder) { nil }

  func place(_ points: CGFloat, hidden: Bool) {
    if width.constant != points { width.constant = points }
    let side = splitViewItems[0]
    if side.isCollapsed != hidden { side.isCollapsed = hidden }
  }

  override func toggleSidebar(_ sender: Any?) {
    host.toggleSidebar(sender)
  }
}
