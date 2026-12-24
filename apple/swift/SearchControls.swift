import UIKit

@objc(ExactSearchAction) final class SearchAction: UIButton {
  var previous: UIView?
  var mode = UITextField.ViewMode.never
  var generation: UInt32 = 0

  override func accessibilityActivate() -> Bool {
    guard isEnabled else { return false }
    sendActions(for: .touchUpInside)
    return true
  }
}

extension SearchEvents {
  func searchBar(_ bar: UISearchBar, selectedScopeButtonIndexDidChange index: Int) {
    guard let host = current(bar), let scene = host.snapshot, let scopes,
      scene.acceptsTarget(scopes.node, generation: scopes.generation)
    else { return }
    let options = scene.children(scopes.node)
    guard options.indices.contains(index) else { return }
    let value = scene.name(options[index])
    if !scene.text(scopes.node).utf8.elementsEqual(value.utf8) {
      host.deliverSelectValue(scopes.node, value)
    }
  }
}

// Keep Cancel and Clear in UIKit's trailing slot. The leading slot travels
// with the field even while search covers the navigation buttons.
@MainActor func syncSearchControls(
  _ host: SessionView, _ bar: UISearchBar, _ scene: Snapshot, _ id: UInt32
) {
  let field = bar.searchTextField
  let old = field.leftView as? SearchAction
  guard let events = bar.delegate as? SearchEvents,
    let row: ExactSceneChromeItem = scene.row(id, .chromeitem)
  else { return }
  let item = scene.children(row.header).lazy.compactMap {
    scene.row($0, .chromeitem) as ExactSceneChromeItem?
  }.first { $0.flags & 256 != 0 && $0.header == row.header }
  let selector = (item?.flags ?? 0) & 1024 != 0
  if let old, item == nil || selector {
    field.leftView = old.previous
    field.leftViewMode = old.mode
  }
  if selector, let item, let node = scene.node(item.node) {
    events.scopes = (item.node, node.generation)
    let options = scene.children(item.node)
    let titles = options.map { scene.text($0) }
    if bar.scopeButtonTitles != titles {
      bar.scopeButtonTitles = titles
    }
    let value = scene.text(item.node)
    let selected = options.firstIndex { scene.name($0).utf8.elementsEqual(value.utf8) } ?? 0
    if bar.selectedScopeButtonIndex != selected { bar.selectedScopeButtonIndex = selected }
    bar.accessibilityLabel = scene.name(item.node)
    return
  }
  if events.scopes != nil {
    events.scopes = nil
    bar.scopeButtonTitles = nil
    bar.accessibilityLabel = nil
  }
  guard let item, let node = scene.node(item.node) else { return }
  let action = item.node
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
