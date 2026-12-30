import UIKit

@MainActor func namedBarGroup(_ scene: Snapshot, _ id: UInt32?) -> BarGroup? {
  guard let id, let row: ExactSceneAuthored = scene.row(id, .authored),
    row.state & SceneState.horizontalGroup != 0,
    let _: ExactSceneLabel = scene.row(id, .label)
  else { return nil }
  let title = scene.name(id)
  guard !title.allSatisfy(\.isWhitespace) else { return nil }
  return BarGroup(title: title, compact: row.state & SceneState.compactGroup != 0)
}

private final class GroupMenuButton: ProjectedBarButton {
  var members: [UIBarButtonItem] = []
  func update(_ group: UIBarButtonItemGroup) {
    isEnabled = members.contains(where: \.isEnabled)
    menu = UIMenu(title: title ?? "", children: overflowCommands(members))
    group.menuRepresentation = menu
  }

  override func represents(_ item: UIBarButtonItem) -> Bool { members.contains(item) }
}

// A compact group and its overflow menu hold copies of each member's actions.
@MainActor func refreshBarGroup(_ item: ProjectedBarButton) {
  guard item.toolbarGroup != nil, let bar = item.owner?.navigationItem else { return }
  for group in bar.leadingItemGroups + bar.trailingItemGroups {
    let button = (group.representativeItem ?? group.barButtonItems.first) as? GroupMenuButton
    if let button, button.represents(item) { button.update(group) }
  }
}

@MainActor func barGroups(
  _ scene: Snapshot, _ items: [UIBarButtonItem]
) -> [UIBarButtonItemGroup] {
  func owner(_ item: UIBarButtonItem) -> UInt32? {
    (item as? ProjectedBarButton)?.toolbarGroup
  }
  var rest = items[...]
  var groups: [UIBarButtonItemGroup] = []
  while let first = rest.first {
    guard let id = owner(first), let group = namedBarGroup(scene, id) else {
      groups.append(UIBarButtonItemGroup(barButtonItems: [first], representativeItem: nil))
      rest = rest.dropFirst()
      continue
    }
    let run = rest.prefix { owner($0) == id }
    rest = rest.dropFirst(run.count)
    let buttons = Array(run)
    let button = GroupMenuButton()
    button.toolbarGroup = id
    button.members = buttons
    button.title = group.title
    button.accessibilityLabel = group.title
    let native = UIBarButtonItemGroup(
      barButtonItems: group.compact ? [button] : buttons,
      representativeItem: group.compact ? nil : button)
    button.update(native)
    groups.append(native)
  }
  return groups
}

// A compact button and its expanded members occupy one slot between module items.
@MainActor func replaceGroupSlots(_ current: [UIBarButtonItem], with buttons: [UIBarButtonItem])
  -> [UIBarButtonItem]
{
  func takeSlot(_ items: inout ArraySlice<UIBarButtonItem>) -> ArraySlice<UIBarButtonItem> {
    let start = items.startIndex
    let all = items
    if let id = (items.popFirst() as? ProjectedBarButton)?.toolbarGroup {
      items = items.drop { ($0 as? ProjectedBarButton)?.toolbarGroup == id }
    }
    return all[start..<items.startIndex]
  }
  var old = current[...]
  var next = buttons[...]
  var result: [UIBarButtonItem] = []
  while let first = old.first {
    let slot = takeSlot(&old)
    if first is ProjectedBarSpace { continue }
    result += first is ProjectedBarButton ? takeSlot(&next) : slot
  }
  result += next
  return result
}

// A module can set the item arrays, which clears UIKit's groups on that side.
@MainActor func preserveBarGroups(_ bar: UINavigationItem) -> (() -> Void)? {
  let left = bar.leadingItemGroups
  let right = bar.trailingItemGroups
  guard (left + right).contains(where: { $0.barButtonItems.first is ProjectedBarButton }) else {
    return nil
  }
  return {
    @MainActor func restored(_ groups: [UIBarButtonItemGroup], _ modules: [UIBarButtonItem])
      -> [UIBarButtonItemGroup]
    {
      groups.filter { $0.barButtonItems.first is ProjectedBarButton }
        + modules.filter { !($0 is ProjectedBarButton) }.map {
          UIBarButtonItemGroup(barButtonItems: [$0], representativeItem: nil)
        }
    }
    if bar.leadingItemGroups.isEmpty {
      bar.leadingItemGroups = restored(left, bar.leadingButtons ?? [])
    }
    if bar.trailingItemGroups.isEmpty {
      bar.trailingItemGroups = restored(right, Array((bar.trailingButtons ?? []).reversed()))
    }
  }
}
