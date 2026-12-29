import UIKit

private enum SidebarSlot: UInt32 {
  case header = 1024
  case footer = 2048
  case bottom = 4096
}

// UIKit reuses its header and footer views. The scene subtree stays with its pane.
@available(iOS 18.0, *)
private struct SidebarConfiguration: UIContentConfiguration {
  let pane: ContentPane
  let height: CGFloat

  func updated(for state: UIConfigurationState) -> Self { self }
  func makeContentView() -> UIView & UIContentView { SidebarView(self) }
}

@available(iOS 18.0, *)
private final class SidebarView: UIView, UIContentView {
  private var content: SidebarConfiguration
  var configuration: UIContentConfiguration {
    get { content }
    set {
      guard let next = newValue as? SidebarConfiguration else { return }
      if content.pane !== next.pane, content.pane.view.superview === self {
        content.pane.view.removeFromSuperview()
      }
      content = next
      invalidateIntrinsicContentSize()
      setNeedsLayout()
    }
  }

  init(_ content: SidebarConfiguration) {
    self.content = content
    super.init(frame: .zero)
  }
  required init?(coder: NSCoder) { nil }

  override var intrinsicContentSize: CGSize {
    CGSize(width: UIView.noIntrinsicMetric, height: content.height)
  }

  override func systemLayoutSizeFitting(
    _ targetSize: CGSize, withHorizontalFittingPriority horizontal: UILayoutPriority,
    verticalFittingPriority vertical: UILayoutPriority
  ) -> CGSize {
    CGSize(width: targetSize.width, height: content.height)
  }

  override func didMoveToWindow() {
    super.didMoveToWindow()
    if window != nil {
      setNeedsLayout()
      if let host = content.pane.host { SidebarContent.installed(host)?.visibility() }
    }
  }

  override func layoutSubviews() {
    super.layoutSubviews()
    guard window != nil else { return }
    let pane = content.pane
    if pane.view.superview !== self { addSubview(pane.view) }
    if pane.view.frame != bounds { pane.view.frame = bounds }
    pane.report()
  }

  override func willMove(toWindow next: UIWindow?) {
    if next == nil { endEditing(true) }
    super.willMove(toWindow: next)
  }
}

@MainActor
private final class SidebarContent {
  static let key = unsafeBitCast(SidebarContent.self, to: UnsafeRawPointer.self)
  var panes: [SidebarSlot: ContentPane] = [:]
  weak var tabs: UITabBarController?

  static func installed(_ host: SessionView) -> SidebarContent? {
    objc_getAssociatedObject(host, key) as? SidebarContent
  }

  var shown: Bool {
    guard #available(iOS 18.0, *), let tabs, tabs.mode == .tabSidebar,
      tabs.traitCollection.userInterfaceIdiom == .pad, !tabs.sidebar.isHidden,
      !tabs.isTabBarHidden, tabs.viewIfLoaded?.window != nil
    else { return false }
    return true
  }

  func visibility() {
    let hidden = !shown
    var changed = false
    for pane in panes.values where pane.view.isHidden != hidden {
      changed = true
      if hidden { pane.view.endEditing(true) }
      pane.view.isHidden = hidden
    }
    if changed { UIMenuSystem.main.setNeedsRevalidate() }
  }

  @available(iOS 18.0, *)
  func configure(_ controller: UITabBarController, _ scene: Snapshot) {
    let sidebar = controller.sidebar
    func content(_ slot: SidebarSlot) -> SidebarConfiguration? {
      guard let pane = panes[slot], let node = scene.node(pane.root) else { return nil }
      return SidebarConfiguration(pane: pane, height: max(1, ceil(CGFloat(node.height))))
    }
    func changed(_ old: UIContentConfiguration?, _ next: SidebarConfiguration?) -> Bool {
      let prior = old as? SidebarConfiguration
      return prior?.pane !== next?.pane || prior?.height != next?.height
    }
    let header = content(.header)
    if changed(sidebar.headerContentConfiguration, header) {
      sidebar.headerContentConfiguration = header
    }
    let footer = content(.footer)
    if changed(sidebar.footerContentConfiguration, footer) {
      sidebar.footerContentConfiguration = footer
    }
    let bottom = content(.bottom)
    let bar = sidebar.bottomBarView as? SidebarView
    if changed(bar?.configuration, bottom) {
      if let bar, let bottom {
        bar.configuration = bottom
      } else {
        sidebar.bottomBarView = bottom.map(SidebarView.init)
      }
    }
  }
}

@MainActor func sidebarParent(_ host: SessionView, _ id: UInt32) -> UIView? {
  SidebarContent.installed(host)?.panes.values.first { $0.root == id }?.view
}

@MainActor func hiddenSidebarRoots(_ host: SessionView) -> Set<UInt32>? {
  guard let content = SidebarContent.installed(host) else { return nil }
  let hidden = !content.shown
  let roots = content.panes.values.compactMap { pane in
    hidden || pane.viewIfLoaded?.window == nil ? pane.root : nil
  }
  return roots.isEmpty ? nil : Set(roots)
}

@MainActor func syncSidebarContent(
  _ host: SessionView, _ tabs: UITabBarController?, _ bar: UInt32
) {
  guard let scene = host.snapshot else { return }
  let current = SidebarContent.installed(host)
  var previous = current?.panes ?? [:]
  var next: [SidebarSlot: ContentPane] = [:]
  var added: [ContentPane] = []
  if tabs != nil, let parent = UInt32(exactly: scene.parent(bar)) {
    for column in scene.children(parent) where column != bar {
      for id in scene.children(column) {
        guard let row: ExactSceneTabBarItem = scene.row(id, .tabbaritem), row.bar == bar,
          let slot = SidebarSlot(rawValue: row.flags), next[slot] == nil, let node = scene.node(id)
        else { continue }
        if let pane = previous[slot], pane.root == id, pane.generation == node.generation {
          next[slot] = previous.removeValue(forKey: slot)
        } else {
          let pane = ContentPane(host, id, node.generation, mounted: sidebarParent)
          pane.view.backgroundColor = .clear
          next[slot] = pane
          added.append(pane)
        }
      }
    }
  }
  guard current != nil || !next.isEmpty else { return }
  let content = current ?? SidebarContent()
  let changed = content.tabs !== tabs || !previous.isEmpty || !added.isEmpty
  content.panes = next
  content.tabs = tabs
  if current == nil || next.isEmpty {
    objc_setAssociatedObject(
      host, SidebarContent.key, next.isEmpty ? nil : content, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  }
  for pane in previous.values {
    pane.view.endEditing(true)
    pane.view.removeFromSuperview()
    pane.releaseOwner()
  }
  if changed {
    var views: [ObjectIdentifier: UIView] = [:]
    var layers: [ObjectIdentifier: CALayer] = [:]
    func mount(_ id: UInt32) {
      host.mount(
        id, ordering: true, tail: false, framing: true, lastView: &views, lastLayer: &layers)
      if host.views[id] == nil {
        for child in host.paintChildren(id, in: scene) { mount(child) }
      }
    }
    for pane in added + previous.values where scene.node(pane.root)?.generation == pane.generation {
      mount(pane.root)
    }
  }
  if #available(iOS 18.0, *), let tabs {
    tabs.sidebar.delegate = host
    content.configure(tabs, scene)
  }
  content.visibility()
}

@available(iOS 18.0, *)
extension SessionView {
  func tabBarController(
    _ tabs: UITabBarController, sidebarVisibilityWillChange sidebar: UITabBarController.Sidebar,
    animator: UITabBarController.Sidebar.Animating
  ) {
    SidebarContent.installed(self)?.visibility()
    animator.addCompletion { [weak self] in
      if let self { SidebarContent.installed(self)?.visibility() }
    }
  }
}
