import AppKit

@inline(__always) private func resizeSidebarDocument<T>(_: T) {}

@MainActor func refreshDialogSections(_ host: SessionView) {
  guard let sidebar = host.window?.contentViewController as? WindowSidebar,
    sidebar.hasSections, let scene = host.snapshot
  else { return }
  sidebar.sync(scene)
}

@MainActor final class WindowSidebar: MacTabSidebar {
  private struct Group: Equatable {
    let heading: Tab
    let links: [Tab]
    let actions: [Tab]
    var item: NSNumber { NSNumber(value: heading.node) }
  }

  private var groups: [Group] = []
  private var location: String?
  private var cursor: NSNumber?
  private var restoring = false
  override var hasSections: Bool { !groups.isEmpty }

  private func group(_ item: Any?) -> Group? {
    groups.first { $0.item == item as? NSNumber }
  }

  private func preference(_ group: Group) -> String? {
    guard let saved, !group.heading.detail.isEmpty else { return nil }
    return saved + ".section." + group.heading.detail
  }

  override func updateRows(_ scene: Snapshot, _ bar: UInt32?, _ old: [Tab]) {
    let blocked = macModalDialog(host) != nil
    var next: [Group] = []
    if let bar, let parent = UInt32(exactly: scene.parent(bar)) {
      func items(_ parent: UInt32, _ flag: UInt32) -> [Tab] {
        scene.children(parent).compactMap { id in
          guard let row: ExactSceneTabBarItem = scene.row(id, .tabbaritem),
            row.bar == bar, row.flags & flag != 0
          else { return nil }
          var item = tab(row, scene)
          if blocked || item.inert
            || (flag == 256 && !scene.acceptsTarget(id, generation: item.generation))
          {
            item.flags |= 2
          }
          return item
        }
      }
      for column in scene.children(parent) where column != bar {
        for heading in items(column, 64) {
          let children = items(heading.node, 256)
          next.append(
            Group(
              heading: heading, links: children.filter { $0.flags & 512 == 0 },
              actions: children.filter { $0.flags & 512 != 0 }))
        }
      }
      let page = scene.entries.filter { $0.modal_group == 0 && entryPresentedStack($0) != 0 }
        .max { $0.order < $1.order }
      location = page.map { entry in
        stringBytes {
          exact_snapshot_side_text(scene.raw, SceneTable.entry.rawValue, entry.visit, $0)
        }
      }
    }
    guard next != groups || tabs.map(\.node) != old.map(\.node) else {
      super.updateRows(scene, bar, old)
      return
    }
    let expanded = Dictionary(
      uniqueKeysWithValues: groups.filter { !$0.links.isEmpty }.map {
        ($0.item, list.isItemExpanded($0.item))
      })
    groups = next
    if group(cursor) == nil { cursor = nil }
    restoring = true
    defer { restoring = false }
    list.reloadData()
    for section in groups {
      let saved = preference(section).flatMap { UserDefaults.standard.object(forKey: $0) as? Bool }
      if expanded[section.item] ?? saved ?? (section.heading.flags & 128 == 0) {
        list.expandItem(section.item)
      } else {
        list.collapseItem(section.item)
      }
    }
  }

  override func updateAccessibility() {
    super.updateAccessibility()
    var row = tabs.count
    for section in groups {
      if section.heading.inert { list.inert.insert(row) }
      row += 1
      if list.isItemExpanded(section.item) {
        for link in section.links {
          if link.inert { list.inert.insert(row) }
          row += 1
        }
      }
    }
    list.setAccessibilityElement(list.inert.count < list.numberOfRows)
  }

  private func disclosure(_ note: Notification, expanded: Bool) {
    guard !restoring, let section = group(note.userInfo?["NSObject"]) else { return }
    if let key = preference(section) { UserDefaults.standard.set(expanded, forKey: key) }
    resizeSidebarDocument(list)
    updateAccessibility()
    selectPublished()
  }

  @objc func outlineViewItemDidExpand(_ note: Notification) { disclosure(note, expanded: true) }
  @objc func outlineViewItemDidCollapse(_ note: Notification) { disclosure(note, expanded: false) }

  override func selectPublished() {
    for section in groups {
      if let link = section.links.first(where: { $0.detail == location }) {
        let row = list.row(forItem: NSNumber(value: link.node))
        select(row >= 0 ? row : list.row(forItem: section.item))
        return
      }
    }
    super.selectPublished()
  }

  override func outlineView(_ list: NSOutlineView, numberOfChildrenOfItem item: Any?) -> Int {
    item == nil ? tabs.count + groups.count : group(item)?.links.count ?? 0
  }

  override func outlineView(_ list: NSOutlineView, child index: Int, ofItem item: Any?) -> Any {
    if let section = group(item) { return NSNumber(value: section.links[index].node) }
    if index >= tabs.count { return groups[index - tabs.count].item }
    return super.outlineView(list, child: index, ofItem: item)
  }

  override func outlineView(_ list: NSOutlineView, isItemExpandable item: Any) -> Bool {
    group(item)?.links.isEmpty == false
  }

  private func link(_ item: Any?) -> Tab? {
    guard let item, let section = group(list.parent(forItem: item)) else { return nil }
    return section.links.first { $0.node == (item as? NSNumber)?.uint32Value }
  }

  override func destination(_ row: Int) -> Tab? {
    guard row >= 0 && row < list.numberOfRows else { return nil }
    if NSApp.currentEvent?.type == .leftMouseUp { focus(nil) }
    return super.destination(row) ?? link(list.item(atRow: row))
  }

  override func outlineView(_ list: NSOutlineView, viewFor column: NSTableColumn?, item: Any)
    -> NSView?
  {
    if let section = group(item) {
      let cell = SidebarHeading()
      cell.configure(section.heading.title, focused: cursor == section.item)
      host.trackPointer(
        in: cell, activity: .activeInKeyWindow, events: .mouseEnteredAndExited, for: cell)
      for action in section.actions {
        let button = SidebarButton(title: action.title, target: self, action: #selector(invoke))
        button.item = action
        button.controlSize = .small
        button.bezelStyle = .inline
        button.isEnabled = !action.disabled
        button.setAccessibilityIdentifier(action.identifier)
        button.setAccessibilityElement(!action.inert)
        if let spoken = action.spoken { button.setAccessibilityLabel(spoken) }
        cell.stack.addArrangedSubview(button)
      }
      cell.reveal()
      return cell
    }
    if let child = link(item) {
      let cell = NSTableCellView()
      let label = NSTextField(labelWithString: child.title)
      label.lineBreakMode = .byTruncatingTail
      label.frame = cell.bounds
      label.autoresizingMask = [.width, .height]
      if child.disabled { label.textColor = .disabledControlTextColor }
      cell.textField = label
      cell.addSubview(label)
      if let spoken = child.spoken {
        cell.setAccessibilityLabel(spoken)
        label.cell?.setAccessibilityElement(false)
      }
      cell.setAccessibilityIdentifier(child.identifier)
      return cell
    }
    return super.outlineView(list, viewFor: column, item: item)
  }

  @objc private func invoke(_ button: SidebarButton) {
    if let action = button.item { press(action) }
  }

  private func focus(_ item: NSNumber?) {
    let old = cursor
    cursor = item
    for id in [old, item].compactMap({ $0 }) {
      let row = list.row(forItem: id)
      if row >= 0 {
        if id == item { list.scrollRowToVisible(row) }
        (list.view(atColumn: 0, row: row, makeIfNecessary: true) as? SidebarHeading)?.focused =
          id == item
      }
    }
  }

  override func sectionKey(_ event: NSEvent) -> Bool {
    guard hasSections, event.modifierFlags.isDisjoint(with: [.command, .option, .control, .shift])
    else { return false }
    if macModalDialog(host) != nil { return true }
    let current = cursor.map { list.row(forItem: $0) } ?? list.selectedRow
    let section = group(list.item(atRow: current))
    switch event.keyCode {
    case 123, 124:
      if let section {
        guard !section.heading.disabled else { return true }
        if event.keyCode == 123 {
          list.collapseItem(section.item)
        } else {
          list.expandItem(section.item)
        }
      } else if event.keyCode == 123, let item = list.item(atRow: current),
        let parent = group(list.parent(forItem: item))
      {
        focus(parent.item)
      } else {
        return false
      }
    case 125, 126:
      let step = event.keyCode == 125 ? 1 : -1
      var row = current + step
      while row >= 0 && row < list.numberOfRows {
        if let section = group(list.item(atRow: row)), !section.heading.disabled {
          focus(section.item)
          break
        }
        if let tab = destination(row), !tab.disabled && !tab.inert {
          if press(tab) { focus(nil) }
          break
        }
        row += step
      }
    case 36, 49:
      guard let section else { return false }
      if !event.isARepeat, let action = section.actions.first, press(action) { focus(nil) }
    default: return false
    }
    return true
  }
}

private final class SidebarButton: NSButton {
  var item: MacTabSidebar.Tab?
}

private final class SidebarHeading: NSTableCellView {
  let stack = NSStackView()
  var focused = false { didSet { reveal() } }
  private var hovered = false

  func configure(_ title: String, focused: Bool) {
    let label = NSTextField(labelWithString: title)
    label.font = .systemFont(ofSize: NSFont.smallSystemFontSize, weight: .semibold)
    label.lineBreakMode = .byTruncatingTail
    label.setContentHuggingPriority(.defaultLow, for: .horizontal)
    label.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
    textField = label
    stack.addArrangedSubview(label)
    stack.frame = bounds
    stack.autoresizingMask = [.width, .height]
    addSubview(stack)
    self.focused = focused
  }

  override func mouseEntered(with event: NSEvent) {
    hovered = true
    reveal()
  }
  override func mouseExited(with event: NSEvent) {
    hovered = false
    reveal()
  }

  func reveal() {
    textField?.textColor = focused ? .controlAccentColor : .secondaryLabelColor
    for button in stack.arrangedSubviews.dropFirst() { button.isHidden = !hovered && !focused }
  }
}
