import AppKit

let macSegmentFlag: UInt32 = 1 << 13

/// The tab list of a page's header, in the middle of the toolbar.
final class MacTitleSegments: MacSegments {
  weak var host: SessionView?
  private var tabs: [MacToolbarHost.ItemSpec] = []

  override func press(_ index: Int) {
    guard let host, !host.routeSheets.transitioning, let toolbar = macInputWindow(host)?.toolbar,
      toolbar.items.contains(where: { $0.view === self }), tabs.indices.contains(index)
    else { return }
    _ = host.performAccessiblePress(tabs[index].nodeId)
  }

  @objc private func chooseItem(_ item: NSMenuItem) { press(item.tag) }

  func show(_ next: [MacToolbarHost.ItemSpec], label: String, id: String?, in item: NSToolbarItem) {
    cell?.setAccessibilityLabel(label)
    cell?.setAccessibilityIdentifier(id)
    item.label = label
    guard next != tabs, let host else { return }
    tabs = next
    segmentCount = tabs.count
    // An item with a view is always off in the overflow menu, so the menu lists the tabs itself.
    let menu = NSMenu(title: label)
    menu.autoenablesItems = false
    for (i, tab) in tabs.enumerated() {
      let icon = tab.symbolName.flatMap {
        macTemplateIcon($0, 17)
          ?? NSImage(systemSymbolName: $0, accessibilityDescription: tab.title)
      }
      setLabel(icon == nil ? tab.title : "", forSegment: i)
      setImage(icon, forSegment: i)
      setToolTip(tab.toolTip ?? (icon == nil ? nil : tab.title), forSegment: i)
      setEnabled(tab.enabled, forSegment: i)
      let entry = NSMenuItem(title: tab.title, action: #selector(chooseItem), keyEquivalent: "")
      entry.target = self
      entry.tag = i
      entry.isEnabled = tab.enabled
      entry.state = tab.flags & 512 != 0 ? .on : .off
      menu.addItem(entry)
    }
    selection = tabs.firstIndex { $0.flags & 512 != 0 } ?? -1
    if selectedSegment != selection { selectedSegment = selection }
    cell?.setAccessibilityRole(.tabGroup)
    identify(tabs.map { host.testIds[$0.nodeId] ?? "" }, tabs: true)
    let entry = NSMenuItem(title: label, action: nil, keyEquivalent: "")
    entry.submenu = menu
    item.menuFormRepresentation = entry
  }
}

/// One item for the header of each page in `actions`. A tab list that stays keeps its control.
@MainActor func macToolbarSegments(
  _ host: SessionView, _ scene: Snapshot, _ toolbar: MacToolbarHost,
  _ actions: [MacToolbarHost.Action]
) -> [NSToolbarItem] {
  let tabs = actions.filter { $0.item.flags & macSegmentFlag != 0 }
  var routes: [UInt32] = []
  for tab in tabs where !routes.contains(tab.route) { routes.append(tab.route) }
  return routes.compactMap { route in
    let own = tabs.filter { $0.route == route }.sorted { $0.ordinal < $1.ordinal }.map(\.item)
    guard let list = own.first.flatMap({ appToolbarChromeRow(scene, $0.nodeId)?.results }),
      let node = scene.node(list)
    else { return nil }
    let id = NSToolbarItem.Identifier("exact.segments.\(list).\(node.generation)")
    let item =
      toolbar.segments.first { $0.itemIdentifier == id } ?? NSToolbarItem(itemIdentifier: id)
    let control = item.view as? MacTitleSegments ?? MacTitleSegments(frame: .zero)
    if item.view == nil {
      control.prepare()
      control.host = host
      item.view = control
      item.visibilityPriority = .high
    }
    let named: ExactSceneLabel? = scene.row(list, .label)
    let label = named == nil ? scene.sideText(route, .chrome) : scene.name(list)
    control.show(own, label: label, id: host.testIds[list], in: item)
    return item
  }
}
