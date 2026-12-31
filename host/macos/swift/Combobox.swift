import AppKit

/// Resolve both references against the same applied revision. An option can disappear
/// while the field and its active id stay unchanged.
@MainActor struct MacComboboxes {
  private(set) var nodes = Set<UInt32>()
  private var fields: [UInt32: any NSAccessibilityProtocol] = [:]

  func controls(_ list: NSView?) -> Bool {
    guard let list else { return false }
    return fields.values.contains {
      ($0.accessibilityLinkedUIElements()?.first as? NSView) === list
    }
  }

  mutating func applied(_ host: SessionView, _ revision: Revision? = nil) {
    guard let scene = host.snapshot else { return }
    if let revision {
      if revision.header.whole != 0 { nodes.removeAll() }
      for row in revision.removals
      where row.table == SceneTable.node.rawValue || row.table == SceneTable.authored.rawValue {
        nodes.remove(UInt32(truncatingIfNeeded: row.key))
      }
      for row in revision.roles {
        switch scene.role(row.node) {
        case .combobox, .listbox, .option: nodes.insert(row.node)
        default: nodes.remove(row.node)
        }
      }
    }
    func reference(_ id: UInt32) -> String {
      stringBytes { exact_snapshot_combo_reference(scene.raw, id, $0) }
    }
    var next: [UInt32: any NSAccessibilityProtocol] = [:]
    var lists: [String: UInt32] = [:]
    var options: [String: UInt32] = [:]
    for id in nodes {
      guard scene.isShown(scene.path(id), in: host) else { continue }
      switch scene.role(id) {
      case .combobox:
        if let field = host.views[id] as? NSTextField {
          next[id] = NSAccessibility.unignoredDescendant(of: field) as? NSAccessibilityProtocol
        }
      case .listbox, .option:
        let name = reference(id)
        guard !name.isEmpty else { continue }
        if scene.role(id) == .listbox { lists[name] = id } else { options[name] = id }
      default: break
      }
    }
    for (id, field) in fields where next[id] !== field {
      Self.update(field, false, nil, nil)
      field.setAccessibilityRole(.textField)
    }
    for (id, field) in next {
      let state: ExactSceneAuthored? = scene.row(id, .authored)
      let expanded = (state?.state ?? 0) & macComboExpanded != 0
      if field.accessibilityRole() != .comboBox { field.setAccessibilityRole(.comboBox) }
      let names = reference(id)
        .split(separator: "\0", omittingEmptySubsequences: false)
      guard names.count == 2,
        let listID = names[0].split(whereSeparator: \.isWhitespace).lazy.compactMap({
          lists[String($0)]
        }).first,
        let list = host.views[listID]
      else {
        Self.update(field, expanded, nil, nil)
        continue
      }
      let active = expanded ? options[String(names[1])].flatMap { host.views[$0] } : nil
      Self.update(field, expanded, list, active?.isDescendant(of: list) == true ? active : nil)
    }
    fields = next
  }

  private static func update(
    _ field: any NSAccessibilityProtocol, _ expanded: Bool, _ list: NSView?, _ option: NSView?
  ) {
    let previous = field.accessibilityLinkedUIElements()?.first as? NSView
    let old = field.accessibilitySharedFocusElements()?.first as? NSView
    let changed = field.isAccessibilityExpanded() != expanded
    if previous !== list {
      previous?.setAccessibilitySelectedChildren([])
      field.setAccessibilityLinkedUIElements(list.map { [$0] } ?? [])
    }
    if changed { field.setAccessibilityExpanded(expanded) }
    if previous !== list || old !== option {
      let active = option.map { [$0] } ?? []
      field.setAccessibilitySharedFocusElements(active)
      list?.setAccessibilitySelectedChildren(active)
      if let list { NSAccessibility.post(element: list, notification: .selectedChildrenChanged) }
    }
    if changed {
      NSAccessibility.post(element: field, notification: .init(rawValue: "AXExpandedChanged"))
    }
  }
}
