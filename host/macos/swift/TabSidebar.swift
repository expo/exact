import AppKit

/// The tabs of the root `tablist` as the sidebar of a window. The app owns the selection: a click
/// or an arrow key presses the tab, and the list shows the tab that the app publishes.
@MainActor
final class MacTabSidebar: NSSplitViewController, NSOutlineViewDataSource,
  NSOutlineViewDelegate
{
  private struct Tab: Equatable {
    let node: UInt32
    let generation: UInt32
    let title: String
    /// The authored label where it is not the title.
    let spoken: String?
    let symbol: String
    let badge: String
    let flags: UInt32
    let identifier: String?
    var selected: Bool { flags & 1 != 0 }
    var disabled: Bool { flags & 2 != 0 }
    var inert: Bool { flags & 16 != 0 }
  }

  let list = MacTabList()
  private let side: NSSplitViewItem
  unowned let host: SessionView
  private var tabs: [Tab] = []
  private var closed = false
  /// The time of the event that proposed the last row.
  private var proposed: TimeInterval? = 0
  private var collapse: NSKeyValueObservation?

  init(_ page: SessionView) {
    host = page
    let scroll = NSScrollView(frame: NSRect(x: 0, y: 0, width: 200, height: page.frame.height))
    scroll.drawsBackground = false
    scroll.hasVerticalScroller = true
    scroll.autohidesScrollers = true
    scroll.documentView = list
    let (edge, content) = (NSViewController(), NSViewController())
    (edge.view, content.view) = (scroll, page)
    side = NSSplitViewItem(sidebarWithViewController: edge)
    super.init(nibName: nil, bundle: nil)
    let column = NSTableColumn(identifier: .init("tab"))
    list.addTableColumn(column)
    list.outlineTableColumn = column
    list.headerView = nil
    list.style = .sourceList
    list.indentationPerLevel = 0
    (list.dataSource, list.delegate) = (self, self)
    (list.target, list.action) = (self, #selector(choose))
    (side.minimumThickness, side.maximumThickness) = (160, 320)
    side.isCollapsed = true
    addSplitViewItem(side)
    addSplitViewItem(NSSplitViewItem(viewController: content))
    // A hidden list is no stop of the Tab key.
    collapse = side.observe(\.isCollapsed) { [weak page] _, _ in
      MainActor.assumeIsolated { page?.keyViewLoopDirty = true }
    }
  }

  required init?(coder: NSCoder) { nil }

  /// A page without tabs, such as a dialog that hides them, has no sidebar. The next page with
  /// tabs has it as the person left it.
  func sync(_ snapshot: Snapshot) {
    var next: [Tab] = []
    var label = ""
    for id in snapshot.all {
      guard let bar: ExactSceneTabBar = snapshot.row(id, .tabbar), bar.adaptive != 0,
        bar.hidden == 0
      else { continue }
      label = snapshot.name(id)
      let rows: [ExactSceneTabBarItem] = snapshot.children(id).compactMap {
        snapshot.row($0, .tabbaritem)
      }
      next = rows.sorted { $0.ordinal < $1.ordinal }.map { tab($0, snapshot) }
      break
    }
    let old = tabs
    tabs = next
    list.setAccessibilityLabel(label)
    list.inert = IndexSet(next.indices.filter { next[$0].inert })
    list.setAccessibilityElement(!next.allSatisfy(\.inert))
    if !list.isAccessibilityElement(), list.window?.firstResponder === list {
      list.window?.makeFirstResponder(nil)
    }
    host.keyViewLoopDirty = true
    if old.map(\.node) != next.map(\.node) {
      list.reloadData()
    } else {
      let changed = IndexSet(next.indices.filter { old[$0] != next[$0] })
      if !changed.isEmpty { list.reloadData(forRowIndexes: changed, columnIndexes: [0]) }
    }
    if old.isEmpty != next.isEmpty {
      if next.isEmpty { closed = side.isCollapsed }
      side.isCollapsed = next.isEmpty || closed
    }
    let selected = next.firstIndex(where: \.selected)
    if selected != (list.selectedRow < 0 ? nil : list.selectedRow) {
      list.selectRowIndexes(selected.map { [$0] } ?? [], byExtendingSelection: false)
    }
  }

  private func tab(_ row: ExactSceneTabBarItem, _ snapshot: Snapshot) -> Tab {
    let (title, symbol, badge) = decodeLenPrefixed3(snapshot.sideText(row.node, .tabbaritem))
    let authored: ExactSceneLabel? = snapshot.row(row.node, .label)
    let label = authored == nil ? "" : snapshot.name(row.node)
    return Tab(
      node: row.node, generation: snapshot.node(row.node)?.generation ?? 0, title: title,
      spoken: label.isEmpty || label == title ? nil : label, symbol: symbol, badge: badge,
      flags: row.flags, identifier: host.testIds[row.node])
  }

  // A click on the shown tab proposes no row. It presses the tab here, which returns the tab to
  // its first screen. AppKit sends the action after any other click too.
  @objc private func choose() {
    if NSApp.currentEvent?.timestamp != proposed, tabs.indices.contains(list.clickedRow) {
      press(tabs[list.clickedRow])
    }
  }

  private func press(_ tab: Tab) {
    guard !tab.disabled, host.snapshot?.node(tab.node)?.generation == tab.generation else { return }
    _ = host.performAccessiblePress(tab.node)
  }

  override func validateUserInterfaceItem(_ item: NSValidatedUserInterfaceItem) -> Bool {
    guard item.action == #selector(toggleSidebar) else {
      return super.validateUserInterfaceItem(item)
    }
    (item as? NSMenuItem)?.title = macMenuTitle(side.isCollapsed ? "Show Sidebar" : "Hide Sidebar")
    return !tabs.isEmpty
  }

  func outlineView(_ list: NSOutlineView, numberOfChildrenOfItem item: Any?) -> Int {
    item == nil ? tabs.count : 0
  }

  func outlineView(_ list: NSOutlineView, child index: Int, ofItem item: Any?) -> Any {
    NSNumber(value: tabs[index].node)
  }

  func outlineView(_ list: NSOutlineView, isItemExpandable item: Any) -> Bool { false }

  /// The press runs after AppKit has finished with the event, because it can change the rows. While
  /// the button is down the choice can still change, and `choose` presses at the end.
  func outlineView(
    _ list: NSOutlineView, selectionIndexesForProposedSelection rows: IndexSet
  ) -> IndexSet {
    let event = NSApp.currentEvent
    if event?.type != .leftMouseDown, event?.type != .leftMouseDragged, var row = rows.first,
      row != list.selectedRow
    {
      proposed = event?.timestamp
      let step = row > list.selectedRow ? 1 : -1
      // An arrow key passes a disabled tab and an inert one.
      while event?.type == .keyDown, tabs.indices.contains(row),
        tabs[row].disabled || tabs[row].inert
      { row += step }
      if tabs.indices.contains(row) {
        let tab = tabs[row]
        DispatchQueue.main.async { [weak self] in self?.press(tab) }
      }
    }
    return list.selectedRowIndexes
  }

  func outlineView(_ list: NSOutlineView, viewFor column: NSTableColumn?, item: Any) -> NSView? {
    guard let tab = tabs.first(where: { $0.node == (item as? NSNumber)?.uint32Value })
    else { return nil }
    let cell = NSTableCellView()
    let (title, badge) = (
      NSTextField(labelWithString: tab.title), NSTextField(labelWithString: tab.badge)
    )
    title.lineBreakMode = .byTruncatingTail
    title.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
    badge.textColor = .secondaryLabelColor
    let icon =
      macTemplateIcon(tab.symbol, 16)
      ?? NSImage(systemSymbolName: tab.symbol, accessibilityDescription: nil)
    let image = NSImageView(image: icon ?? NSImage())
    let row = NSStackView(views: icon == nil ? [title, badge] : [image, title, badge])
    row.setHuggingPriority(.defaultLow, for: .horizontal)
    title.setContentHuggingPriority(.defaultLow, for: .horizontal)
    (row.spacing, badge.isHidden) = (6, tab.badge.isEmpty)
    row.frame = cell.bounds
    row.autoresizingMask = [.width, .height]
    cell.addSubview(row)
    (cell.textField, cell.imageView) = (title, image)
    // The symbol stands beside its name.
    image.cell?.setAccessibilityElement(false)
    if tab.disabled {
      title.textColor = .disabledControlTextColor
      image.contentTintColor = .disabledControlTextColor
    }
    if let spoken = tab.spoken {
      cell.setAccessibilityLabel(spoken)
      title.cell?.setAccessibilityElement(false)
    }
    cell.setAccessibilityIdentifier(tab.identifier)
    return cell
  }
}

final class MacTabList: NSOutlineView {
  /// The rows that accessibility leaves out. AppKit has no such setting for a row.
  var inert = IndexSet()

  // AppKit reads rows through the attributes, and children through both interfaces.
  override func accessibilityAttributeValue(_ name: NSAccessibility.Attribute) -> Any? {
    let value = super.accessibilityAttributeValue(name)
    guard !inert.isEmpty, [.children, .rows, .visibleRows, .selectedRows].contains(name),
      let elements = value as? NSArray,
      let rows = super.accessibilityAttributeValue(.rows) as? NSArray
    else { return value }
    if inert.count == numberOfRows { return [] }
    let hidden = NSSet(array: inert.filter { $0 < rows.count }.map { rows[$0] })
    return elements.filter { !hidden.contains($0) }
  }

  override func accessibilityChildren() -> [Any]? {
    inert.isEmpty
      ? super.accessibilityChildren() : accessibilityAttributeValue(.children) as? [Any]
  }

  /// An outline view passes the Tab key on, and nothing behind it moves the focus.
  override func keyDown(with event: NSEvent) {
    guard event.keyCode == 48,
      event.modifierFlags.isDisjoint(with: [.command, .control, .option])
    else { return super.keyDown(with: event) }
    if event.modifierFlags.contains(.shift) {
      window?.selectKeyView(preceding: self)
    } else {
      window?.selectKeyView(following: self)
    }
  }
}

@MainActor func placeMacPage(_ window: ExactWindow, _ page: SessionView) {
  let frame = window.frame
  let sidebar = MacTabSidebar(page)
  sidebar.view.frame = page.frame
  window.contentViewController = sidebar
  // A new content controller gives the window its own size.
  window.setFrame(frame, display: false)
}

@MainActor func pageBesideSidebar(_ window: NSWindow) -> SessionView? {
  (window.contentViewController as? MacTabSidebar)?.host
}

@MainActor func syncMacSidebar(_ host: SessionView, _ snapshot: Snapshot, _ revision: Revision) {
  let (bar, label) = (SceneTable.tabbar.rawValue, SceneTable.label.rawValue)
  let isTab = { (id: UInt32) in
    (snapshot.row(id, .tabbaritem) as ExactSceneTabBarItem?) != nil
  }
  guard
    revision.header.whole != 0 || !revision.tab_bars.isEmpty || !revision.tab_bar_items.isEmpty
      || revision.labels.contains(where: { isTab($0.node) })
      || revision.removals.contains(where: {
        $0.table == bar || $0.table == label && isTab(UInt32(truncatingIfNeeded: $0.key))
      })
  else { return }
  (host.window?.contentViewController as? MacTabSidebar)?.sync(snapshot)
}

/// Whether the sidebar shows this tab. Its row in the page is covered and has no size.
func macSidebarTab(_ snapshot: Snapshot, _ id: UInt32) -> Bool {
  guard let tab: ExactSceneTabBarItem = snapshot.row(id, .tabbaritem),
    let bar: ExactSceneTabBar = snapshot.row(tab.bar, .tabbar)
  else { return false }
  return bar.adaptive != 0 && bar.hidden == 0
}

@MainActor func appendMacSidebar(_ host: SessionView, _ stops: inout [NSView], in window: NSWindow)
{
  guard let sidebar = window.contentViewController as? MacTabSidebar,
    !sidebar.splitViewItems[0].isCollapsed, sidebar.list.isAccessibilityElement()
  else { return }
  stops.append(sidebar.list)
}

@MainActor func addMacSidebarCommand(to main: NSMenu) {
  let item = macMenuSection("View", title: macMenuTitle("View"))
  main.insertItem(item, at: main.numberOfItems - 1)
  let toggle = item.submenu!.addItem(
    withTitle: macMenuTitle("Show Sidebar"),
    action: #selector(NSSplitViewController.toggleSidebar(_:)), keyEquivalent: "s")
  toggle.keyEquivalentModifierMask = [.command, .control]
}
