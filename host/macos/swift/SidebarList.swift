import AppKit

/// The lists with `listStyle="sidebar"`. While a split shows two columns, the first one has the
/// material of a sidebar, and the row that links to the page beside it is selected. The scene owns
/// the selection: it is the URL of that page.
@MainActor final class MacSidebarLists {
  private var lists: Set<UInt32> = []
  private var columns: [UInt32: MacSidebarColumn] = [:]

  /// The column that `scroll` fills, while the split shows two.
  func column(_ scroll: UInt32) -> MacSidebarColumn? { columns[scroll] }

  /// The list takes the focus for these rows, as a table does.
  func holds(_ row: UInt32) -> Bool { columns.values.contains { $0.rows.contains(row) } }

  func sync(_ host: SessionView, _ scene: Snapshot, _ revision: Revision, _ touched: Set<UInt32>) {
    if revision.header.whole != 0 { lists.removeAll() }
    for site in revision.sites where site.grouped_edges & (1 << 13) != 0 {
      lists.insert(site.node)
    }
    guard !lists.isEmpty || !columns.isEmpty else { return }
    let tables = [SceneTable.entry, .href].reduce(UInt64(0)) { $0 | 1 << $1.rawValue }
    let changed =
      revision.header.whole != 0 || revision.header.tables & tables != 0
      || !revision.removals.isEmpty
    for list in lists.union(columns.keys) {
      guard changed || touches(scene, list, touched) else { continue }
      if scene.node(list) == nil { lists.remove(list) }
      let shown = lists.contains(list) ? pane(host, scene, list) : nil
      if (shown == nil) != (columns[list] == nil) { host.keyViewLoopDirty = true }
      guard let (page, path) = shown, let scroll = host.views[list] as? SceneScrollView else {
        columns.removeValue(forKey: list)?.clear()
        continue
      }
      let column = columns[list] ?? MacSidebarColumn()
      columns[list] = column
      column.display(host, scene, page, scroll, path)
    }
  }

  private func touches(_ scene: Snapshot, _ list: UInt32, _ touched: Set<UInt32>) -> Bool {
    func above(_ id: UInt32) -> some Sequence<UInt32> {
      sequence(first: id) { UInt32(exactly: scene.parent($0)) }
    }
    return above(list).contains(where: touched.contains)
      || touched.contains { above($0).contains(list) }
  }

  /// The page that holds the list and the URL of the page beside it. A placeholder has none.
  private func pane(_ host: SessionView, _ scene: Snapshot, _ list: UInt32) -> (NSView, String)? {
    let entries = scene.entries.filter { $0.modal_group == 0 }
    let above = Set(sequence(first: list) { UInt32(exactly: scene.parent($0)) })
    guard let entry = entries.first(where: { $0.column == 0 && above.contains($0.node) }),
      host.routeRoots.visible.contains(entry.node), let page = host.views[entry.node],
      page.frame.width < host.placement(entry.outlet, in: scene).frame.width
    else { return nil }
    // A page that the detail pushes keeps the row of the first one.
    let detail = entries.filter { $0.outlet == entry.outlet && $0.column == 1 }
      .min { $0.order < $1.order }
    let path = detail.map { detail in
      stringBytes {
        exact_snapshot_side_text(scene.raw, SceneTable.entry.rawValue, detail.visit, $0)
      }
    }
    return (page, path ?? "")
  }
}

@MainActor final class MacSidebarColumn {
  private(set) var rows: [UInt32] = []
  private var selected: UInt32?
  /// The row that a key pressed last. The engine may still owe the revision that selects it.
  private var pressed: (row: UInt32, time: TimeInterval)?
  private let backing = MacSidebarBacking(.sidebar)
  private let plate = MacSidebarPlate(.selection)

  fileprivate func clear() {
    backing.removeFromSuperview()
    mark(nil, nil)
  }

  fileprivate func display(
    _ host: SessionView, _ scene: Snapshot, _ page: NSView, _ scroll: SceneScrollView,
    _ path: String
  ) {
    // The author's own background replaces the material.
    let paint = (page as? SceneBoxView)?.paint
    if paint.map({ $0.background_light | $0.background_dark }) ?? 0 != 0 {
      backing.removeFromSuperview()
    } else if backing.superview !== page {
      backing.frame = page.bounds
      page.addSubview(backing, positioned: .below, relativeTo: nil)
    }
    rows = []
    var matches: [UInt32] = []
    for section in scene.children(scroll.nodeId) {
      for id in scene.subtree([section]) {
        guard let link: ExactSceneHref = scene.row(id, .href), link.external == 0,
          host.views[id] is SceneControlView
        else { continue }
        rows.append(id)
        if !path.isEmpty, scene.sideText(id, .href).utf8.elementsEqual(path.utf8) {
          matches.append(id)
        }
      }
    }
    let next = matches.count == 1 ? matches.first : nil
    if next != selected { pressed = nil }
    selected = next
    mark(next.flatMap { host.views[$0] as? SceneControlView }, scroll)
  }

  private func mark(_ row: SceneControlView?, _ scroll: SceneScrollView?) {
    if let old = plate.row, old !== row { old.setAccessibilitySelected(false) }
    guard let row, let card = row.superview else {
      plate.clear()
      plate.removeFromSuperview()
      return
    }
    if !row.isAccessibilitySelected() { row.setAccessibilitySelected(true) }
    plate.follow(row, scroll?.flippedDoc)
    if plate.superview !== card { card.addSubview(plate, positioned: .below, relativeTo: nil) }
    if plate.frame != row.frame { plate.frame = row.frame }
  }

  /// Presses the row above or below, or the first or last one. Returns the view to bring in sight.
  func move(_ host: SessionView, up: Bool, toEnd: Bool, at time: TimeInterval) -> NSView? {
    guard let scene = host.snapshot else { return nil }
    // A refused visit brings no revision. A table would not wait for one either.
    if let last = pressed, time - last.time > 1 { pressed = nil }
    let open = rows.filter { id in
      scene.node(id).map { $0.flags & SceneFlag.disabled == 0 && $0.height > 0 } == true
        && !scene.inert(id)
    }
    let from = pressed?.row ?? selected
    var target = up ? open.last : open.first
    if toEnd {
      target = up ? open.first : open.last
    } else if let from, let at = open.firstIndex(of: from) {
      let next = at + (up ? -1 : 1)
      target = open.indices.contains(next) ? open[next] : nil
    }
    guard let target, target != from, let view = host.views[target] else { return nil }
    pressed = (target, time)
    _ = host.performAccessiblePress(target)
    return view
  }
}

/// Decoration under the views of the scene, which never takes a click.
class MacSidebarBacking: NSVisualEffectView {
  init(_ material: Material) {
    super.init(frame: .zero)
    self.material = material
    blendingMode = .behindWindow
    state = .followsWindowActiveState
    autoresizingMask = [.width, .height]
    wantsLayer = true
    layer?.zPosition = -1
    setAccessibilityElement(false)
  }

  required init?(coder: NSCoder) { nil }

  override func hitTest(_ point: NSPoint) -> NSView? { nil }
}

/// AppKit's selection in a source list. It has the accent colour while its list has the keys.
private final class MacSidebarPlate: MacSidebarBacking {
  private(set) weak var row: SceneControlView?
  private weak var list: NSView?
  private var focus: NSKeyValueObservation?

  override init(_ material: Material) {
    super.init(material)
    autoresizingMask = []
    // The radius of a selected row in a source list (macOS 27.3).
    if #available(macOS 26.0, *) { layer?.cornerRadius = 8 } else { layer?.cornerRadius = 5 }
    layer?.masksToBounds = true
  }

  required init?(coder: NSCoder) { nil }

  func follow(_ next: SceneControlView, _ list: NSView?) {
    self.list = list
    guard next !== row else { return update() }
    clear()
    row = next
    update()
  }

  func clear() {
    emphasize(false)
    row = nil
  }

  override func viewDidMoveToWindow() {
    super.viewDidMoveToWindow()
    let center = NotificationCenter.default
    center.removeObserver(self)
    focus = nil
    guard let window else { return }
    for name in [NSWindow.didBecomeKeyNotification, NSWindow.didResignKeyNotification] {
      center.addObserver(self, selector: #selector(update), name: name, object: window)
    }
    focus = window.observe(\.firstResponder) { [weak self] _, _ in
      MainActor.assumeIsolated { self?.update() }
    }
    update()
  }

  @objc private func update() {
    guard let row, let list else { return emphasize(false) }
    emphasize(row.window?.isKeyWindow == true && row.window?.firstResponder === list)
  }

  private func emphasize(_ keys: Bool) {
    guard keys != isEmphasized else { return }
    isEmphasized = keys
    state = keys ? .active : .followsWindowActiveState
    // The label and the symbol take their light colours on the accent.
    guard let row else { return }
    row.appearance = keys ? NSAppearance(named: .darkAqua) : nil
    if let host = row.enclosingSessionView(), let scene = host.snapshot {
      host.refreshAppearances(in: scene.subtree([row.nodeId]))
    }
  }
}

@inline(__always) func isMacSidebarBacking(_ view: NSView) -> Bool { view is MacSidebarBacking }
