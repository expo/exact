import UIKit

/// The field keeps its native editable value. Only the suggestion count goes in its label.
/// Moving between options posts one announcement without moving the accessibility cursor.
@MainActor private final class Comboboxes {
  static let key = unsafeBitCast(Comboboxes.self, to: UnsafeRawPointer.self)
  private var fields = Set<UInt32>()
  private var lists = Set<UInt32>()
  private struct Active: Equatable {
    let field: UInt32
    let option: UInt32
    let name: String
  }
  private var spoken: Active?

  func apply(_ host: SessionView, _ scene: Snapshot, _ revision: Revision) {
    if revision.header.whole != 0 {
      fields.removeAll()
      lists.removeAll()
    }
    for row in revision.removals
    where row.table == SceneTable.node.rawValue || row.table == SceneTable.authored.rawValue {
      let id = UInt32(truncatingIfNeeded: row.key)
      fields.remove(id)
      lists.remove(id)
    }
    for row in revision.roles {
      let id = row.node
      fields.remove(id)
      lists.remove(id)
      switch scene.role(id) {
      case .combobox where scene.node(id)?.kind == SceneKind.field.rawValue: fields.insert(id)
      case .listbox: lists.insert(id)
      default: break
      }
    }
    if let spoken, !fields.contains(spoken.field) { self.spoken = nil }
    for id in fields {
      if let field = host.views[id] as? UITextField {
        refresh(field, id, host, scene)
      }
    }
  }

  func focus(_ field: UITextField, _ id: UInt32, _ host: SessionView, _ focused: Bool) {
    if focused, let scene = host.snapshot, scene.role(id) == .combobox {
      refresh(field, id, host, scene)
    } else if spoken?.field == id {
      spoken = nil
    }
  }

  // A repeated component can mount more than one list with the same authored id.
  private func nearest(_ matches: [UInt32], to field: UInt32, in scene: Snapshot) -> UInt32? {
    guard matches.count > 1 else { return matches.first }
    let ids = Set(matches)
    var parent = scene.parent(field)
    while let root = UInt32(exactly: parent) {
      if let list = scene.subtree([root]).first(where: ids.contains) { return list }
      parent = scene.parent(root)
    }
    return matches.min()
  }

  private func refresh(_ field: UITextField, _ id: UInt32, _ host: SessionView, _ scene: Snapshot) {
    let expanded = host.accessState(id) & SceneState.expanded != 0
    var label = scene.name(id)
    if !label.isEmpty { label += ", " }
    label += "suggestions"
    if #unavailable(iOS 18) { label += expanded ? ", expanded" : ", collapsed" }
    var active: Active?
    if expanded {
      let names = comboReference(scene, id).split(separator: "\0", omittingEmptySubsequences: false)
      let covered = coveredControllerRoots(host)
      func exposed(_ node: UInt32) -> Bool {
        !scene.inert(node) && !host.accessPathHidden(node, in: scene, covered: covered)
          && host.views[node]?.isHidden != true
      }
      var count = 0
      if names.count == 2, exposed(id),
        let list = names[0].split(whereSeparator: \.isWhitespace).lazy.compactMap({ name in
          let matches = self.lists.filter { exposed($0) && comboReference(scene, $0) == name }
          return self.nearest(Array(matches), to: id, in: scene)
        }).first
      {
        for option in scene.subtree([list]) where scene.role(option) == .option && exposed(option) {
          count += 1
          if field.isFirstResponder, !names[1].isEmpty, comboReference(scene, option) == names[1] {
            let name = scene.name(option)
            if !name.isEmpty { active = Active(field: id, option: option, name: name) }
          }
        }
      }
      label += count == 1 ? ", 1 result" : ", \(count) results"
    }
    if field.accessibilityTraits.contains(.button) { field.accessibilityTraits.remove(.button) }
    if field.accessibilityLabel != label { field.accessibilityLabel = label }
    if let active, spoken != active {
      spoken = active
      UIAccessibility.post(notification: .announcement, argument: observeCombo(field, active.name))
    } else {
      if active == nil && spoken?.field == id { spoken = nil }
      _ = observeCombo(field, nil)
    }
  }
}

@MainActor func refreshComboboxes(_ host: SessionView, _ revision: Revision) {
  guard let scene = host.snapshot else { return }
  let held = objc_getAssociatedObject(host, Comboboxes.key) as? Comboboxes
  // A conditional field can appear after its list has mounted.
  if held == nil
    && !revision.roles.contains(where: {
      let role = scene.role($0.node)
      return role == .combobox || role == .listbox
    })
  {
    return
  }
  let reader = held ?? Comboboxes()
  if held == nil {
    objc_setAssociatedObject(host, Comboboxes.key, reader, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  }
  reader.apply(host, scene, revision)
}

@MainActor func comboFocus(_ host: SessionView, _ input: TextInputView, _ focused: Bool) {
  guard let field = input as? UITextField, let id = UInt32(exactly: field.tag),
    host.views[id] === field,
    let reader = objc_getAssociatedObject(host, Comboboxes.key) as? Comboboxes
  else { return }
  reader.focus(field, id, host, focused)
}

@inline(__always) private func observeCombo(_: some UIView, _ option: String?) -> String? { option }
