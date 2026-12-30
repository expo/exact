import UIKit

@MainActor func makeBarSelect(_ host: SessionView, _ id: UInt32, _ scene: Snapshot)
  -> ProjectedBarButton?
{
  guard scene.node(id)?.kind == SceneKind.select.rawValue else { return nil }
  let button = HeaderSelect()
  button.show(host, id, scene)
  return button
}

@MainActor private func refreshBarGroup<T>(_: T) {}

@MainActor func refreshBarSelects(
  _ host: SessionView, _ scene: Snapshot, _ touched: Set<UInt32>, _ ancestors: Set<UInt32>,
  _ gates: Set<UInt32>
) {
  guard !touched.isEmpty || !ancestors.isEmpty || !gates.isEmpty else { return }
  for (id, item) in host.projectedBarItems {
    guard let select = item as? HeaderSelect, select.revision != scene.header.revision else {
      continue
    }
    if touched.contains(id) || ancestors.contains(id) {
      select.show(host, id, scene)
    } else if gates.contains(id), let node = scene.node(id) {
      let enabled =
        select.menu?.children.isEmpty == false
        && scene.acceptsTarget(id, generation: node.generation)
      if select.isEnabled != enabled {
        select.isEnabled = enabled
        refreshBarGroup(select)
      }
    }
  }
}

private final class HeaderSelect: ProjectedBarButton {
  var revision: UInt64 = 0

  func show(_ host: SessionView, _ id: UInt32, _ scene: Snapshot) {
    guard let node = scene.node(id) else { return }
    revision = scene.header.revision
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
          let menu,
          menu.children.contains(where: { ($0 as? UIAction)?.identifier == action.identifier })
        else { return }
        // UIKit marks the pick even if the app declines it without publishing a frame.
        let restore = { [weak host, weak self] (_: Bool) in
          guard let host, let self, self.menu === menu, host.projectedBarItems[id] === self,
            let live = host.snapshot,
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
    isEnabled = !actions.isEmpty && scene.acceptsTarget(id, generation: generation)
    for (action, option) in zip(menu?.children ?? [], options) {
      if let name = option.name { action.accessibilityLabel = name }
    }
    refreshBarGroup(self)
  }
}
