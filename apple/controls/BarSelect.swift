import UIKit

@MainActor func makeBarSelect(_ host: SessionView, _ id: UInt32, _ scene: Snapshot)
  -> ProjectedBarButton?
{
  guard scene.node(id)?.kind == SceneKind.select.rawValue else { return nil }
  let button = HeaderSelect()
  button.show(host, id, scene)
  return button
}

@MainActor func refreshBarSelects(
  _ host: SessionView, _ scene: Snapshot, _ touched: Set<UInt32>, _ ancestors: Set<UInt32>
) {
  for (id, item) in host.projectedBarItems where touched.contains(id) || ancestors.contains(id) {
    (item as? HeaderSelect)?.show(host, id, scene)
  }
}

private final class HeaderSelect: ProjectedBarButton {
  func show(_ host: SessionView, _ id: UInt32, _ scene: Snapshot) {
    guard let node = scene.node(id) else { return }
    let generation = node.generation
    let options = scene.selectOptions(id)
    let chosen = scene.selectIndex(id, options)
    let actions = options.enumerated().map { index, option in
      // UIKit hides the title of a selected action that has an image.
      UIAction(
        title: option.label, subtitle: option.line, attributes: option.disabled ? .disabled : [],
        state: index == chosen ? .on : .off
      ) { [weak host, weak self] action in
        guard let host, let self, isEnabled, !option.disabled,
          host.projectedBarItems[id] === self, let live = host.snapshot,
          live.acceptsTarget(id, generation: generation),
          menu?.children.contains(where: { ($0 as? UIAction)?.identifier == action.identifier })
            == true
        else { return }
        // UIKit marks the pick even if the app declines it without publishing a frame.
        let restore = { [weak host, weak self] (_: Bool) in
          guard let host, let self, host.projectedBarItems[id] === self, let live = host.snapshot,
            live.node(id)?.generation == generation
          else { return }
          self.show(host, id, live)
        }
        if !host.deliverSelectValue(id, option.value, completion: restore) { restore(false) }
      }
    }
    changesSelectionAsPrimaryAction = false
    menu = UIMenu(options: .singleSelection, children: actions)
    changesSelectionAsPrimaryAction = chosen != nil
    title = chosen.map { options[$0].label } ?? ""
    accessibilityLabel = scene.name(id)
    accessibilityValue = title
    isEnabled = !actions.isEmpty && node.flags & SceneFlag.disabled == 0
    for (action, option) in zip(menu?.children ?? [], options) {
      if let name = option.name { action.accessibilityLabel = name }
    }
  }
}
