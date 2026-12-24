import UIKit

private final class SearchAction: UIButton {
  var previous: UIView?
  var mode = UITextField.ViewMode.never
  var generation: UInt32 = 0

  override func accessibilityActivate() -> Bool {
    guard isEnabled else { return false }
    sendActions(for: .touchUpInside)
    return true
  }
}

// Keep Cancel and Clear in UIKit's trailing slot. The leading slot travels
// with the field even while search covers the navigation buttons.
@MainActor func syncSearchControls(
  _ host: SessionView, _ bar: UISearchBar, _ scene: Snapshot, _ id: UInt32
) {
  let field = bar.searchTextField
  let old = field.leftView as? SearchAction
  guard let row: ExactSceneChromeItem = scene.row(id, .chromeitem),
    let action = scene.children(row.header).first(where: { child in
      guard let item: ExactSceneChromeItem = scene.row(child, .chromeitem) else { return false }
      return item.flags & 256 != 0 && item.header == row.header
    }), let node = scene.node(action),
    let item: ExactSceneChromeItem = scene.row(action, .chromeitem)
  else {
    if let old {
      field.leftView = old.previous
      field.leftViewMode = old.mode
    }
    return
  }
  let button: SearchAction
  if let old, old.tag == Int(action), old.generation == node.generation {
    button = old
  } else {
    button = SearchAction(type: .system)
    button.tag = Int(action)
    button.generation = node.generation
    button.previous = old == nil ? field.leftView : old?.previous
    button.mode = old?.mode ?? field.leftViewMode
    button.addAction(
      UIAction { [weak field, weak button] _ in
        guard let field, let button, field.leftView === button,
          let host = searchFieldOwner(field), let scene = host.snapshot,
          scene.acceptsTarget(action, generation: button.generation)
        else { return }
        host.dispatchPress(action, generation: button.generation, snapshot: scene)
      }, for: .touchUpInside)
    field.leftView = button
    field.leftViewMode = .always
  }
  let (title, _, label) = host.searchControlSpec(action)
  button.accessibilityIdentifier = host.testIdentifier(action)
  button.accessibilityLabel = label.isEmpty ? title : label
  button.setTitle(title.isEmpty ? label : title, for: .normal)
  button.isEnabled = scene.acceptsTarget(action, generation: node.generation)
  button.isSelected = item.flags & 512 != 0
  button.sizeToFit()
}
